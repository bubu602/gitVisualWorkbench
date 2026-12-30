#include <algorithm>
#include <array>
#if defined(__linux__)
#include <sys/stat.h>
#endif
#include <QCryptographicHash>
#include <QRegularExpression>
#include <QDateTime>
#include <QElapsedTimer>
#include <functional>
#include <QSpinBox>
#include <QTextEdit>
#include <QPlainTextEdit>
#include "MainWindow.h"
#include "AppTheme.h"
#include "SourceCaptureGlyphs.h"

#include <QApplication>
#include <QAction>
#include <QCheckBox>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QDir>
#include <QDirIterator>
#include <QDialog>
#include <QDialogButtonBox>
#include <QInputDialog>
#include <QItemSelectionModel>
#include <QMessageBox>
#include <QListWidget>
#include <QMetaMethod>
#include <QTimer>
#include <QFile>
#include <QFileDialog>
#include <QInputMethodEvent>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QLocale>
#include <QProcess>
#include <QPointer>
#include <QPushButton>
#include <QRadioButton>
#include <QSet>
#include <QMap>
#include <QScrollArea>
#include <QScrollBar>
#include <QSplitter>
#include <QSettings>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QTableWidget>
#include <QHeaderView>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QtTest/QtTest>

// Only the test harness writes in its own new temporary directory. The same
// MainWindow, private pipe and read-only core as the application handle every
// request, including external lock collisions and stale snapshots.
class WorkspaceFlowTest final : public QObject {
    Q_OBJECT
    QTemporaryDir temp_;
    QString git_, root_;
    int fixture_ = 0;

    QProcessEnvironment fixtureGitEnvironment() const {
        auto env=QProcessEnvironment::systemEnvironment();
        for(const auto &name:env.keys())if(name.startsWith("GIT_",Qt::CaseInsensitive))env.remove(name);
        // Qt's platform null device is suitable for process stdin, not for
        // Git's config parser on every OS. Use an actual exclusive empty
        // regular file in the disposable test root, never the user's config.
        env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));
        env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("HOME",temp_.path());env.insert("XDG_CONFIG_HOME",temp_.path());
        return env;
    }
    bool fixtureNativeSucceeded(QProcess &p,int timeout=15000) const {
        const bool finished=p.waitForFinished(timeout);
        if(finished&&p.exitStatus()==QProcess::NormalExit&&p.exitCode()==0)return true;
        auto error=QString::fromUtf8(p.readAllStandardError().left(2048));
        if(!root_.isEmpty())error.replace(root_,QStringLiteral("<fixture-repository>"),Qt::CaseInsensitive);
        error.replace(temp_.path(),QStringLiteral("<fixture-root>"),Qt::CaseInsensitive);
        error.replace("\r","\\r").replace("\n","\\n");
        qWarning().noquote()<<"Actual native fixture Git failed:"<<(p.arguments().isEmpty()?QStringLiteral("<no-command>"):p.arguments().first())
                            <<"finished"<<finished<<"exit status"<<p.exitStatus()<<"exit code"<<p.exitCode()<<"process error"<<p.errorString()<<"stderr"<<error;
        return false;
    }
    static bool fixtureFullOid(const QByteArray &oid,int expected){
        return (expected==40||expected==64)&&oid.size()==expected&&std::all_of(oid.cbegin(),oid.cend(),[](char c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');});
    }
    bool git(const QStringList &args) const {
        QProcess p;
        p.setProcessEnvironment(fixtureGitEnvironment());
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
    // Optional actual rendered fixture capture; normal CI uses no capture path.
    // Output is source-build evidence, never an installed or release claim.
    static bool captureCommonFixture(QWidget *dialog,const QString &name){
        const auto dir=qEnvironmentVariable("GITDOCK_COMMON_SOURCE_CAPTURE");if(dir.isEmpty())return true;
        QDir target(dir);QString captureName=name;
        if(qEnvironmentVariableIsSet("GITDOCK_SOURCE_CAPTURE_UNIQUE")){
            const auto safeTag=[](const char *raw){
                auto tag=QString::fromUtf8(raw?raw:"");tag.replace(QRegularExpression("[^A-Za-z0-9_-]"),"_");
                return tag.left(100);
            };
            const auto test=safeTag(QTest::currentTestFunction()),data=safeTag(QTest::currentDataTag());
            if(test.isEmpty())return false;
            captureName+="--"+test+(data.isEmpty()?QString{}:"--"+data);
        }
        const auto path=target.filePath(captureName+".png");
        if(!target.exists()||QFileInfo::exists(path)||!dialog||!dialog->isVisible()){
            qWarning().noquote()<<"Source capture precondition failed:"<<path<<"dir exists"<<target.exists()<<"file exists"<<QFileInfo::exists(path)<<"visible"<<(dialog&&dialog->isVisible());return false;}
#ifdef Q_OS_WIN
        // A real widget can be visible yet contain nothing but missing-glyph
        // boxes under Windows offscreen. Refuse before a PNG is written.
        if(!SourceCaptureGlyphs::captureFonts(dialog))return false;
#endif
        const auto pixels=dialog->grab();const bool saved=pixels.width()>=480&&pixels.height()>=260&&pixels.save(path,"PNG");
        if(!saved)qWarning().noquote()<<"Source capture failed:"<<path<<"viewport"<<pixels.size()<<"widget"<<dialog->size()<<"title"<<dialog->windowTitle();return saved;
    }
    static bool pinnedFixtureCaptureEnabled(){
        return qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST")&&!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE");
    }
    // Only an independently bound disposable fixture index readback, never a
    // command entry or added source mutation. Used solely to certify captures.
    QByteArray pinnedFixtureIndexBytes(const QString &path) const {
        QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);
        env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(root_);
        p.start(git_,{"-c","maintenance.auto=false","-c","gc.auto=0","show",":"+path});if(!p.waitForFinished(10000)||p.exitCode()!=0)return {};return p.readAllStandardOutput();
    }
    // A modal may execute a nested event loop before QTRY starts. In that
    // loop a bounded fixture watchdog must be able to close every remaining
    // actual Qt dialog; otherwise a failed assertion becomes a shard timeout.
    static bool postModal(QObject *object,const char *slot){return object&&QMetaObject::invokeMethod(object,slot,Qt::QueuedConnection);}
    // Native Mac message boxes deliberately expose an empty windowTitle.
    // Match an exact production semantic ID, the class, and the title when
    // the platform provides it; callers still verify body/buttons/selection.
    static QMessageBox *identifiedMessage(QDialog *dialog,const char *name,const QString &title){
        auto *box=qobject_cast<QMessageBox*>(dialog);
        return box&&box->objectName()==QLatin1String(name)&&(box->windowTitle().isEmpty()||box->windowTitle()==title)?box:nullptr;
    }
    // QFileSystemModel loads asynchronously, including when a saved
    // QFileDialog directory is reused by the second export. Do not repeatedly
    // reset the directory or fail at the first pre-model selection observation.
    // Every submitted action is through the actual nonnative dialog's enabled
    // accept button, with an exact canonical path checked again on the queued
    // turn. The test phase changes only after the real dialog accepts.
    struct FixtureFileChooser {
        QPointer<QFileDialog> dialog;QElapsedTimer wait;QString target;bool directory=false;
        bool submitted=false;int attempts=0,acceptAttempts=0;qint64 lastInput=0,lastSubmit=0;
        static bool exact(QFileDialog *f,const QString &expected,bool dir){
            if(!f||expected.isEmpty())return false;
            const auto selected=f->selectedFiles();if(selected.size()!=1)return false;
            const QFileInfo info(selected.first());
            return (dir?info.isDir():info.isFile())&&info.canonicalFilePath()==expected;
        }
        bool drive(QFileDialog *f,const QString &path,bool dir,QObject *context,
                   const std::function<void()> &accepted,const std::function<void()> &rejected){
            const QFileInfo expected(path);const auto canonical=expected.canonicalFilePath();
            if(canonical.isEmpty()||!(dir?expected.isDir():expected.isFile())||
                f->fileMode()!=(dir?QFileDialog::Directory:QFileDialog::ExistingFile))return false;
            if(dialog!=f){
                dialog=f;target=canonical;directory=dir;submitted=false;attempts=0;acceptAttempts=0;
                lastInput=0;lastSubmit=0;wait.start();
                // The absolute path in the real filename edit is independent
                // of stale rows in the previous dialog's directory model.
                f->setDirectory(QFileInfo(canonical).absolutePath());
                QObject::connect(f,&QDialog::accepted,context,[f,canonical,dir,accepted,rejected]{
                    if(exact(f,canonical,dir))accepted();else rejected();
                });
                return true;
            }
            if(target!=canonical||directory!=dir||wait.elapsed()>10000)return false;
            const auto elapsed=wait.elapsed();
            if(submitted){
                // A directory button may navigate instead of closing. Give
                // its validator a bounded second chance, never advance phase
                // on a still-open modal or accept an unverified directory.
                if(elapsed-lastSubmit<1000)return true;
                submitted=false;
                if(acceptAttempts>=2)return false;
            }
            // Let the asynchronous directory model settle, then enter the
            // canonical absolute path in the actual filename control. Retry
            // only on a bounded delayed interval if the model reset it.
            if(attempts==0||!exact(f,target,directory)){
                if(attempts>=3)return true;
                if(elapsed-lastInput<250+(attempts?500:0))return true;
                auto *edit=f->findChild<QLineEdit*>(QStringLiteral("fileNameEdit"));
                if(!edit||!edit->isVisible()||!edit->isEnabled())return true;
                ++attempts;lastInput=elapsed;
                edit->setFocus();edit->selectAll();edit->setText(target);
                return true;
            }
            if(elapsed-lastInput<100)return true;
            auto *buttons=f->findChild<QDialogButtonBox*>();if(!buttons)return true;
            QAbstractButton *acceptButton=nullptr;
            for(auto *button:buttons->buttons())if(buttons->buttonRole(button)==QDialogButtonBox::AcceptRole&&button->isEnabled()){
                if(acceptButton)return false;acceptButton=button;
            }
            if(!acceptButton)return true;
            submitted=true;lastSubmit=elapsed;++acceptAttempts;
            QPointer<QFileDialog> guardedDialog(f);QPointer<QAbstractButton> guardedButton(acceptButton);
            QTimer::singleShot(0,f,[this,guardedDialog,guardedButton]{
                if(!guardedDialog||!guardedButton||dialog!=guardedDialog||!guardedButton->isEnabled()||
                    !exact(guardedDialog,target,directory)){submitted=false;return;}
                guardedButton->click();
            });
            return true;
        }
    };
    static void unwindFixtureModals(){
        if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))postModal(d,"reject");
        for(auto *w:QApplication::topLevelWidgets())if(auto *d=qobject_cast<QDialog*>(w);d&&d->isVisible()&&d->isModal())postModal(d,"reject");
    }
    static QString fixtureModalState(const MainWindow &w,int phase){
        auto *modal=QApplication::activeModalWidget();return QStringLiteral("phase=%1 active=%2 modalClass=%3 modalTitle=%4 status=%5").arg(phase).arg(bool(w.active_)).arg(modal?QString::fromLatin1(modal->metaObject()->className()):QStringLiteral("none"),modal?modal->windowTitle():QStringLiteral("none"),w.status_->text());
    }
    // Maintenance source captures are actual modal results, not restaged
    // screenshots. One queued action per visible dialog and a bounded failure
    // unwind keep capture failure from hanging the Qt test shard.
    struct MaintenanceCaptureDriver {
        QPointer<QDialog> acted;QElapsedTimer deadline;QString problem;QSet<QString> captures;
        void begin(){acted.clear();deadline.start();}
        void fail(const MainWindow &w,int phase,const QString &why){if(problem.isEmpty())problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();}
        QDialog *next(const MainWindow &w,int phase){
            if(problem.isEmpty()&&deadline.isValid()&&deadline.elapsed()>25000)problem="maintenance capture watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return nullptr;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return nullptr;acted=d;return d;
        }
        bool capture(const MainWindow &w,int phase,QDialog *d,const QString &screen){
            if(captures.contains(screen)||!captureCommonFixture(d,screen)){fail(w,phase,"actual maintenance capture failed: "+screen);return false;}captures.insert(screen);return true;
        }
        void post(const MainWindow &w,int phase,QObject *object,const char *slot){if(!postModal(object,slot))fail(w,phase,"cannot queue maintenance modal action");}
        void click(const MainWindow &w,int phase,QDialog *d,const QString &text){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==text&&b->isEnabled()){post(w,phase,b,"click");return;}fail(w,phase,"missing enabled maintenance action: "+text);}
    };
    // Follow real focus traversal, including controls that become available
    // only after a response. Do not send keys directly to unfocused buttons.
    static bool tabTo(QWidget *target, bool backwards = false) {
        if (!target || !target->isVisible() || !target->isEnabled()) {
            qWarning() << "Target unavailable" << target;
            return false;
        }
        QSet<QWidget *> visited;
        QStringList path;
        while (auto *current = QApplication::focusWidget()) {
            if (current->window() != target->window() || visited.contains(current)) break;
            if (current == target) return true;
            visited.insert(current);
            const auto label = current->objectName().isEmpty()
                ? QString::fromLatin1(current->metaObject()->className()) : current->objectName();
            if (path.isEmpty() || path.last() != label) path.append(label);
            if (backwards) QTest::keyClick(current, Qt::Key_Backtab, Qt::ShiftModifier);
            else QTest::keyClick(current, Qt::Key_Tab);
        }
        qWarning() << "Tab did not reach target" << target << path;
        return false;
    }
private slots:
    void sourceCaptureGlyphProbeRejectsEmptyAndMissingCodepoint(){
        QVERIFY(!SourceCaptureGlyphs::hasRealGlyphs(qApp->font(),QString{}));
        // U+FFFF is a permanently reserved Unicode noncharacter, not a
        // displayable character; a .notdef/silent drop must not pass.
        QVERIFY(!SourceCaptureGlyphs::hasRealGlyphs(qApp->font(),QString(QChar(0xffff))));
#ifdef Q_OS_WIN
        if(!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE")){
            QVERIFY(SourceCaptureGlyphs::hasRealGlyphs(qApp->font(),SourceCaptureGlyphs::sample()));
            QDialog dialog;auto *layout=new QVBoxLayout(&dialog);auto *label=new QLabel(SourceCaptureGlyphs::sample(),&dialog);
            QFont bold=label->font();bold.setBold(true);label->setFont(bold);layout->addWidget(label);
            dialog.resize(640,300);dialog.show();QVERIFY(dialog.isVisible());
            QVERIFY(SourceCaptureGlyphs::captureFonts(&dialog));
        }
#endif
    }
    void initTestCase() {
        QVERIFY(temp_.isValid());
        QCoreApplication::setOrganizationName("GitDockTest");
        QCoreApplication::setApplicationName("WorkspaceFlow");
        if(!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE"))applyGitDockTheme(*qApp);
        QSettings::setDefaultFormat(QSettings::IniFormat);
        QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, temp_.path());
        QSettings::setPath(QSettings::IniFormat, QSettings::SystemScope, temp_.path());
        git_ = QFileInfo(QStandardPaths::findExecutable("git")).canonicalFilePath();
        QVERIFY(!git_.isEmpty());
        QFile config(temp_.filePath("empty-global"));QVERIFY(config.open(QIODevice::WriteOnly|QIODevice::NewOnly));config.close();
        const QFileInfo empty(config.fileName());QVERIFY(empty.isFile()&&!empty.isSymLink()&&empty.size()==0);
        // Validate the selected real Git can parse this exact empty fixture
        // file on this host, before native object/ABI assertions run.
        QProcess probe;probe.setProcessEnvironment(fixtureGitEnvironment());probe.setWorkingDirectory(temp_.path());probe.start(git_,{"config","--global","--list"});
        QVERIFY(fixtureNativeSucceeded(probe));QVERIFY(probe.readAllStandardOutput().isEmpty());
    }

    void init() {
        root_ = temp_.filePath(QStringLiteral("workspace fixture %1").arg(++fixture_));
        QVERIFY(QDir().mkdir(root_));
        QStringList initArgs{"init", "-q", "--template=", "-b", "main"};
        if(QByteArray(QTest::currentDataTag()).startsWith("sha256"))initArgs<<"--object-format=sha256";
        else if(QByteArray(QTest::currentDataTag()).startsWith("sha1"))initArgs<<"--object-format=sha1";
        QVERIFY(git(initArgs));
        QVERIFY(write("focus.txt", "head\nkeep\n"));
        QVERIFY(git({"add", "--", "focus.txt"}));
        QVERIFY(git({"commit", "-qm", "base"}));
        QVERIFY(write("focus.txt", "index\nkeep\n"));
        QVERIFY(git({"add", "--", "focus.txt"}));
        QVERIFY(write("focus.txt", "worktree\n"));
    }

    void transportSecurityShowsMaskedHostAndNoConnection(){
        QVERIFY(git({"config","remote.origin.url","https://username:secret-value@example.invalid/private-path?token=private-token"}));
        QVERIFY(git({"config","http.sslVerify","false"}));const auto before=read(".git/config");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool seen=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *mode=d->findChild<QComboBox*>("transportSecurityKind")){mode->setCurrentIndex(3);d->accept();return;}
            auto *table=d->findChild<QTableWidget*>("transportEndpointRows");auto *state=d->findChild<QLabel*>("transportPolicyState");if(!table||!state)return;
            seen=table->rowCount()==1&&table->item(0,2)->text()=="example.invalid"&&state->text().contains(QStringLiteral("不开放写入"));
            for(auto *label:d->findChildren<QLabel*>())seen&=!label->text().contains("secret-value")&&!label->text().contains("private-path");
            d->reject();
        });timer.start();w.transportSecurity_->click();QTRY_VERIFY_WITH_TIMEOUT(seen&&!w.active_,30000);timer.stop();QCOMPARE(read(".git/config"),before);
    }

    void transportDiagnosticRoutesStaySelectedAndOffline_data(){
        QTest::addColumn<int>("mode");QTest::addColumn<QString>("action");QTest::addColumn<int>("tab");
        QTest::newRow("GD169-fetch")<<0<<QString("transportReview")<<1;
        QTest::newRow("GD169-blocked-draft-cancel")<<0<<QString("transportRemoteDraft")<<-1;
        QTest::newRow("GD170-selected-config")<<1<<QString("transportReview")<<0;
        QTest::newRow("GD170-push-risk")<<1<<QString("transportPushRisk")<<3;
        QTest::newRow("GD172-local-refs")<<3<<QString("transportReview")<<1;
        QTest::newRow("GD173-mirror-config")<<4<<QString("transportReview")<<0;
        QTest::newRow("GD174-selected-config")<<5<<QString("transportReview")<<0;
        QTest::newRow("GD174-close-only")<<5<<QString()<<-1;
    }
    void transportDiagnosticRoutesStaySelectedAndOffline(){
        QFETCH(int,mode);QFETCH(QString,action);QFETCH(int,tab);
        const QStringList schemes{"http","http","http","https","ftp","ftps"};
        QVERIFY(git({"remote","add","origin","https://other.invalid/not-selected"}));
        QVERIFY(git({"remote","add","mirror",schemes.at(mode)+"://fixture-user:fixture-secret@mirror.invalid/fixture-private-path?token=fixture-token"}));
        QVERIFY(git({"update-ref","refs/remotes/mirror/main","HEAD"}));
        QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));
        QVERIFY(git({"config","http.sslVerify","false"}));
        const auto config=read(".git/config"),head=read(".git/HEAD"),index=read(".git/index"),work=read("focus.txt"),mirror=read(".git/refs/remotes/mirror/main"),origin=read(".git/refs/remotes/origin/main");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        quint64 first=0;for(const auto &r:w.core_.taskAudit().records())first=std::max(first,r.request);
        // Deliberately start from the wrong tab. Explicit route must replace it.
        w.remoteReviewTab_=tab==3?1:3;
        int stage=0;MaintenanceCaptureDriver driver;QTimer timer;timer.setInterval(10);
        auto masked=[](QDialog *d){
            for(auto *l:d->findChildren<QLabel*>())if(l->text().contains("fixture-secret")||l->text().contains("fixture-private-path")||l->text().contains("fixture-token")||l->text().contains("other.invalid"))return false;
            for(auto *t:d->findChildren<QTableWidget*>())for(int r=0;r<t->rowCount();++r)for(int c=0;c<t->columnCount();++c)
                if(auto *cell=t->item(r,c);cell&&(cell->text().contains("fixture-secret")||cell->text().contains("fixture-private-path")||cell->text().contains("fixture-token")||cell->text().contains("other.invalid")))return false;
            return true;
        };
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=driver.next(w,stage);if(!d)return;
            if(stage==0){
                auto *selector=d->findChild<QComboBox*>("transportSecurityKind");auto *remote=d->findChild<QLineEdit*>("transportRemoteName");
                if(!selector||!remote){driver.fail(w,stage,"transport selection absent");return;}
                selector->setCurrentIndex(mode);remote->setText("mirror");++stage;
                driver.click(w,stage,d,QStringLiteral("只读检测"));return;
            }
            if(stage==1){
                auto *rows=d->findChild<QTableWidget*>("transportEndpointRows");auto *scope=d->findChild<QLabel*>("transportSelectedScope");auto *state=d->findChild<QLabel*>("transportPolicyState");
                if(!rows||rows->rowCount()!=1||!rows->item(0,1)||rows->item(0,1)->text()!=schemes.at(mode)||!rows->item(0,2)||rows->item(0,2)->text()!="mirror.invalid"||
                   !scope||!scope->text().contains("mirror")||!state||!state->text().contains(QStringLiteral("不开放写入"))||!masked(d)){
                    driver.fail(w,stage,"actual selected sanitized endpoint/policy mismatch");return;}
                if(action.isEmpty()){stage=3;driver.click(w,stage,d,QStringLiteral("关闭"));return;}
                auto *go=d->findChild<QPushButton*>(action);
                if(!go||!go->isEnabled()){driver.fail(w,stage,"explicit local route absent");return;}
                if(action=="transportReview"){
                    const QMap<int,QString> screens{{0,"GD-169"},{1,"GD-170"},{3,"GD-172"},{4,"GD-173"},{5,"GD-174"}};
                    if(!screens.contains(mode)||!driver.capture(w,stage,d,screens.value(mode)))return;
                }
                ++stage;driver.post(w,stage,go,"click");return;
            }
            if(stage==2){
                bool selected=false;for(auto *l:d->findChildren<QLabel*>())selected|=l->text().contains(QStringLiteral("远端：mirror"));
                if(!selected||!masked(d)){driver.fail(w,stage,"destination lost selected remote or exposed secret");return;}
                if(tab<0){
                    auto *draft=d->findChild<QLineEdit*>("remoteEndpointValue");
                    if(!draft||!draft->text().isEmpty()||d->windowTitle()!=QStringLiteral("远端地址编辑草稿")){driver.fail(w,stage,"real blank draft not selected");return;}
                    stage=3;driver.click(w,stage,d,QStringLiteral("取消"));return;
                }
                auto *tabs=d->findChild<QTabWidget*>("remoteReviewTabs");auto *tips=d->findChild<QTableWidget*>("remoteReviewTips");auto *send=d->findChild<QPushButton*>("pushReviewExecuteBlocked");
                bool found=false;if(tips)for(int r=0;r<tips->rowCount();++r)if(tips->item(r,0)&&tips->item(r,1)&&tips->item(r,0)->text()=="refs/remotes/mirror/main"&&tips->item(r,1)->text()==QString::fromUtf8(mirror).trimmed())found=true;
                if(!tabs||tabs->currentIndex()!=tab||!found||!send||send->isEnabled()){driver.fail(w,stage,"actual selected offline route tab/tip mismatch");return;}
                stage=3;driver.click(w,stage,d,QStringLiteral("关闭"));return;
            }
            driver.fail(w,stage,"unexpected modal");
        });
        timer.start();driver.begin();QVERIFY(postModal(w.transportSecurity_,"click"));
        QTRY_VERIFY_WITH_TIMEOUT(!driver.problem.isEmpty()||(stage==3&&!w.active_&&!QApplication::activeModalWidget()),30000);
        timer.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));QCOMPARE(stage,3);
        using R=gitdock::v1::Request;int diagnostics=0,reviews=0;
        for(const auto &r:w.core_.taskAudit().records())if(r.request>first){
            QVERIFY(r.action==R::kTransportSecurity||r.action==R::kRemoteReview);
            if(r.action==R::kTransportSecurity)++diagnostics;else ++reviews;
        }
        QCOMPARE(diagnostics,1);QCOMPARE(reviews,tab<0?0:1);
        QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);
        QCOMPARE(read(".git/refs/remotes/mirror/main"),mirror);QCOMPARE(read(".git/refs/remotes/origin/main"),origin);
    }

    void browserDiagnosticReturnsExactHelpTopicWithoutLaunch(){
        QVERIFY(git({"config","help.browser","fixture-unknown-browser"}));
        QVERIFY(git({"config","browser.fixture-unknown-browser.cmd","echo forbidden > browser-forbidden"}));
        const auto config=read(".git/config"),head=read(".git/HEAD"),index=read(".git/index"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        quint64 first=0;for(const auto &r:w.core_.taskAudit().records())first=std::max(first,r.request);
        int stage=0;MaintenanceCaptureDriver driver;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=driver.next(w,stage);if(!d)return;
            if(stage==0){
                auto *mode=d->findChild<QComboBox*>("connectionSecurityMode");auto *go=d->findChild<QPushButton*>("connectionSecurityCheck");
                if(!mode||!go){driver.fail(w,stage,"browser selector missing");return;}
                mode->setCurrentIndex(3);++stage;driver.post(w,stage,go,"click");return;
            }
            if(stage==1){
                auto *source=d->findChild<QLabel*>("browserDiagnosticSource");auto *go=d->findChild<QPushButton*>("browserDiagnosticHelp");
                if(!source||!go||!source->text().contains(QStringLiteral("未知或自定义程序"))||!source->text().contains(QStringLiteral("有效配置未知"))||
                   source->text().contains("fixture-unknown-browser")||source->text().contains("browser-forbidden")){
                    driver.fail(w,stage,"unknown browser diagnostic disclosure/scope mismatch");return;}
                if(!driver.capture(w,stage,d,"GD-168"))return;
                ++stage;driver.post(w,stage,go,"click");return;
            }
            if(stage==2){
                auto *search=d->findChild<QLineEdit*>("commandSearch");auto *rows=d->findChild<QTableWidget*>("commandResults");
                auto *title=d->findChild<QLabel*>("commandSelectedTitle");
                if(!search||search->text()!="GD-168"||!rows||rows->rowCount()!=1||!rows->item(0,0)||rows->item(0,0)->text()!="git web--browse"||
                   !title||title->text()!=QStringLiteral("浏览器选择与帮助")){driver.fail(w,stage,"exact internal help topic lost");return;}
                ++stage;driver.click(w,stage,d,QStringLiteral("返回来源"));return;
            }
            driver.fail(w,stage,"unexpected browser modal");
        });
        timer.start();driver.begin();QVERIFY(postModal(w.connectionSecurity_,"click"));
        QTRY_VERIFY_WITH_TIMEOUT(!driver.problem.isEmpty()||(stage==3&&!w.active_&&!QApplication::activeModalWidget()),30000);
        timer.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));QCOMPARE(stage,3);
        using R=gitdock::v1::Request;int diagnostics=0;
        for(const auto &r:w.core_.taskAudit().records())if(r.request>first){QCOMPARE(r.action,int(R::kConnectionSecurity));++diagnostics;}
        QCOMPARE(diagnostics,1);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("browser-forbidden")));
        QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);
    }

#if defined(Q_OS_LINUX)

    void unbornStageActualFiveOfSeven_data(){
        QTest::addColumn<QString>("format");QTest::addColumn<bool>("existingIndex");
        QTest::newRow("sha1-absent")<<QStringLiteral("sha1")<<false;QTest::newRow("sha256-existing")<<QStringLiteral("sha256")<<true;
    }
    void unbornStageActualFiveOfSeven(){
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires build-pinned Git installation");
        QFETCH(QString,format);QFETCH(bool,existingIndex);root_+=QStringLiteral("-unborn");QVERIFY(QDir().mkdir(root_));
        QVERIFY(git({"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        const QByteArray first5="export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: unborn-fixture-only\n";
        const auto live=first5+"    debug: true\n    trace: true\n";QVERIFY(write("application.yml",live));QVERIFY(write(".gitignore","build/\n"));QVERIFY(QDir().mkpath(QDir(root_).filePath(".git/info")));QVERIFY(write(".git/info/exclude","local-secret\n"));
        if(existingIndex){QVERIFY(write("other.txt","retained index\n"));QVERIFY(git({"add","--",".gitignore","other.txt"}));QVERIFY(write("other.txt","retained live\n"));}
        const auto oldIndex=read(".git/index"),head=read(".git/HEAD");const auto path=QDir(root_).filePath("application.yml");
        QTemporaryDir vault;QVERIFY(vault.isValid());QVERIFY(QFile::setPermissions(vault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.unbornStageOpen_->isEnabled(),30000);
        int stage=0;bool valid=true,removing=false;auto currentOldIndex=oldIndex;QString currentVault=vault.path();
        QString problem;QElapsedTimer deadline;FixtureFileChooser picker;QPointer<QDialog> acted;
        auto fail=[&](const QString &why){if(problem.isEmpty()){problem=why+"; "+fixtureModalState(w,stage);qWarning().noquote()<<problem;}unwindFixtureModals();};
        auto progress=[&](int next,const char *action){qInfo().noquote()<<"unborn fixture"<<(removing?"remove":"stage")<<stage<<action;stage=next;};
        auto click=[&](QAbstractButton *b){if(!b||!b->isEnabled()||!postModal(b,"click"))fail("required actual unborn action disabled or could not queue");};
        auto yes=[&](QDialog *d,const char *name,const QString &title){auto *m=identifiedMessage(d,name,title);if(!m||m->defaultButton()!=m->button(QMessageBox::Cancel)||!m->button(QMessageBox::Yes)){fail("unexpected unborn consent modal/default");return;}click(m->button(QMessageBox::Yes));};
        QTimer timer;timer.setInterval(15);connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>95000)fail("unborn fixture modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(stage==0){if(auto *f=qobject_cast<QFileDialog*>(d);f&&f->objectName()=="unbornStagePathPicker"){
                if(!picker.drive(f,path,false,&w,[&,f]{acted=f;progress(1,"exact file accepted");},[&]{fail("file chooser accepted different path");}))fail("exact actual unborn file picker could not select/accept");return;}}
            if(acted==d)return;acted=d;
            if(stage==1&&d->objectName()=="unbornStageReadConsent"){
                auto *m=identifiedMessage(d,"unbornStageReadConsent",removing?QStringLiteral("授权未出生索引行读取"):QStringLiteral("授权未出生新文件原始行读取"));auto *hook=d->findChild<QCheckBox*>("unbornStageAuditedHookConsent");if(!m||!hook||hook->isChecked()){fail("generic unborn consent unexpectedly authorized hook");return;}
                valid &= m->defaultButton()==m->button(QMessageBox::Cancel);progress(2,"raw selection consent");click(m->button(QMessageBox::Yes));return;}
            if(stage==2&&d->objectName()=="unbornStageSelectionDialog"){
                auto *rows=d->findChild<QTableWidget*>("unbornStageRows");auto *go=d->findChild<QPushButton*>("unbornStageReviewRun");auto *right=d->findChild<QTableWidget*>("unbornStageProjectedRows");
                if(!rows||!go||!right||rows->rowCount()!=(removing?5:7)||!rows->item(4,1)||!rows->item(4,1)->text().contains(QStringLiteral("敏感"))){fail("actual masked row scope mismatch");return;}
                rows->selectionModel()->select(QItemSelection(rows->model()->index(removing?4:0,0),rows->model()->index(4,1)),QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);
                valid &= right->rowCount()==(removing?4:5)&&go->isEnabled();progress(3,"exact selected rows");click(go);return;}
            if(stage==3&&d->objectName()=="unbornStageMaskedConsent"){progress(4,"masked row consent");yes(d,"unbornStageMaskedConsent",QStringLiteral("授权遮盖行原始字节"));return;}
            if(stage==4&&d->objectName()=="unbornStageNewBlobReviewConsent"){progress(5,"private new blob consent");yes(d,"unbornStageNewBlobReviewConsent",QStringLiteral("授权独立新对象候选预检"));return;}
            if(stage==5&&d->objectName()=="unbornStageCandidateDialog"){
                auto *rows=d->findChild<QTableWidget*>("unbornStageCandidateRows");auto *pathBox=d->findChild<QLineEdit*>("unbornStageVault");auto *consent=d->findChild<QCheckBox*>("unbornStageBackupConsent");auto *go=d->findChild<QPushButton*>("unbornStageBackupRun");
                if(!rows||!pathBox||!consent||!go||rows->rowCount()!=(removing?4:5)||(!removing&&(!rows->item(4,1)||!rows->item(4,1)->text().contains(QStringLiteral("敏感"))))){fail("actual private candidate mismatch");return;}
                valid &= read(".git/index")==currentOldIndex&&read("application.yml")==live;pathBox->setText(currentVault);consent->setChecked(true);progress(6,"independent durable backup");click(go);return;}
            if(stage==6&&d->objectName()=="unbornStageBackupDialog"){
                auto *consent=d->findChild<QCheckBox*>("unbornStageFinalConsent");auto *blob=d->findChild<QCheckBox*>("unbornStageNewBlobFinalConsent");auto *go=d->findChild<QPushButton*>("unbornStageConfirmRun");
                if(!consent||!blob||!go){fail("actual backup confirmation controls absent");return;}valid &= read(".git/index")==currentOldIndex;consent->setChecked(true);blob->setChecked(true);progress(7,"final exact index/object consent");click(go);return;}
            if(stage==7&&d->objectName()=="unbornStageFinalConfirm"){progress(8,"native CAS final confirmation");yes(d,"unbornStageFinalConfirm",QStringLiteral("确认真实未出生索引修改"));return;}
            if(stage==8&&d->objectName()=="unbornStageResultDialog"){
                auto *result=d->findChild<QLabel*>("unbornStageResult");auto *close=d->findChild<QPushButton*>("unbornStageResultClose");if(!result||!close){fail("actual unborn terminal result controls absent");return;}
                valid &= result->text().contains(QStringLiteral("实际索引已独立读回"))&&(!removing||result->text().contains(QStringLiteral("取消暂存")));progress(9,"native index readback observed");click(close);return;}
            fail("unexpected modal in actual unborn fixture");
        });
        auto runPhase=[&](QPushButton *entry){acted.clear();picker=FixtureFileChooser{};deadline.start();timer.start();QVERIFY(postModal(entry,"click"));
            QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(stage==9&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,stage)),110000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(valid);};
        runPhase(w.unbornStageOpen_);QVERIFY2(problem.isEmpty()&&stage==9&&valid,qPrintable(problem));
        QCOMPARE(read("application.yml"),live);QCOMPARE(read(".git/HEAD"),head);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/main")));QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/logs")));
        QProcess show;show.setWorkingDirectory(root_);auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);
        env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");show.setProcessEnvironment(env);show.start(git_,{"-c","maintenance.auto=false","-c","gc.auto=0","show",":application.yml"});QVERIFY(show.waitForFinished(10000));QCOMPARE(show.exitCode(),0);QCOMPARE(show.readAllStandardOutput(),first5);
        if(existingIndex)QCOMPARE(read("other.txt"),QByteArray("retained live\n"));
        // Same ordinary repository, actual previous five staged rows. Only
        // the masked fifth row is removed; no synthetic first-commit base.
        QTemporaryDir removalVault;QVERIFY(removalVault.isValid());QVERIFY(QFile::setPermissions(removalVault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        removing=true;stage=0;currentOldIndex=read(".git/index");currentVault=removalVault.path();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.unbornUnstageOpen_->isEnabled(),30000);
        runPhase(w.unbornUnstageOpen_);QVERIFY2(problem.isEmpty()&&stage==9&&valid,qPrintable(problem));
        QCOMPARE(read("application.yml"),live);QCOMPARE(read(".git/HEAD"),head);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/main")));QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/logs")));
        show.start(git_,{"-c","maintenance.auto=false","-c","gc.auto=0","show",":application.yml"});QVERIFY(show.waitForFinished(10000));QCOMPARE(show.exitCode(),0);
        QCOMPARE(show.readAllStandardOutput(),QByteArray("export:\n  worker:\n    threads: 4\n    queue-size: 500\n"));if(existingIndex)QCOMPARE(read("other.txt"),QByteArray("retained live\n"));
    }

    void preinstalledAuditedHookFlow01_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void preinstalledAuditedHookFlow01(){
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST")||!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_HOOK_TEST"))QSKIP("explicit isolated build-pinned Git and hook interpreter fixture only");
        QFETCH(QString,format);root_+=QStringLiteral("-preinstalled-hook");QVERIFY(QDir().mkdir(root_));
        QVERIFY(git({"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        const QByteArray first4="export:\n  worker:\n    threads: 4\n    queue-size: 500\n",first5=first4+"    api-key: unborn-fixture-only\n",live=first5+"    debug: true\n    trace: true\n";
        const QByteArray readme="# Fixture\n01\n02\n03\n04\n05\n06\n07\n08\n09\n10\n11\n12\n13\n14\n15\n",kept="fixture-only-private-ignored-content\n",rule="/local.properties\n";
        const QByteArray hook="#!/bin/sh\nIFS= read -r title < \"$1\" || [ -n \"$title\" ] || exit 2\ncase \"$title\" in\n  'chore: '*) exit 0 ;;\n  *) printf '%s\\n' 'summary-prefix-required' >&2; exit 1 ;;\nesac\n";
        auto absolute=[&](const QString &p){return QDir(root_).filePath(p);};
        auto post=[](QAbstractButton *button){QMetaObject::invokeMethod(button,"click",Qt::QueuedConnection);};
        QVERIFY(write("README.md",readme));QVERIFY(write("application.yml",live));QVERIFY(write("local.properties",kept));QVERIFY(QFile::setPermissions(absolute("local.properties"),QFile::ReadOwner|QFile::WriteOwner));
        QVERIFY(QDir().mkpath(absolute(".git/info")));QVERIFY(write(".git/info/exclude","local-secret\n"));QVERIFY(QDir().mkpath(absolute(".git/hooks")));QVERIFY(write(".git/hooks/commit-msg",hook,true));QVERIFY(QFile::setPermissions(absolute(".git/hooks/commit-msg"),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const auto head=read(".git/HEAD");auto snapshot=[&]{QMap<QString,QByteArray> files;QDirIterator it(root_,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(f.open(QIODevice::ReadOnly))files.insert(QDir(root_).relativeFilePath(p),f.readAll());}return files;};
        auto gitRead=[&](const QStringList &args){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");p.setProcessEnvironment(env);p.setWorkingDirectory(root_);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0"}+args);if(!p.waitForFinished(15000)||p.exitCode()!=0)return QByteArray{};return p.readAllStandardOutput();};
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.unbornStageOpen_->isEnabled(),30000);
        // A real UI-selected path, explicit unchecked presence consent, exact
        // selection and separate masked/new-object/durable/CAS confirmations.
        auto stageFile=[&](const QString &path,int initial,int result,bool removing,bool shared){
            QTemporaryDir vault;QVERIFY(vault.isValid());QVERIFY(QFile::setPermissions(vault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto old=read(".git/index");
            int phase=0;bool ok=true;QString issue;FixtureFileChooser chooser;QPointer<QDialog> acted;QTimer timer;timer.setInterval(15);QElapsedTimer elapsed;elapsed.start();
            auto fail=[&](const QString &why){if(issue.isEmpty()){issue=why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<"audited stage:"<<path<<issue;}ok=false;unwindFixtureModals();};
            auto progress=[&](int next,const char *action){qInfo().noquote()<<"audited stage"<<path<<phase<<action;phase=next;};
            connect(&timer,&QTimer::timeout,&w,[&]{
                if(issue.isEmpty()&&elapsed.elapsed()>95000)fail("audited stage modal watchdog");if(!issue.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
                if(phase==0&&!shared){if(auto *f=qobject_cast<QFileDialog*>(d);f&&f->objectName()=="unbornStagePathPicker"){if(!chooser.drive(f,absolute(path),false,&w,[&,f]{acted=f;progress(1,"exact file accepted");},[&]{fail("audited picker accepted wrong path");}))fail("audited exact file chooser could not select/accept");return;}}
                if(acted==d)return;acted=d;
                if(phase==0&&shared&&d->objectName()=="unbornSharedRuleDialog"){auto *literal=d->findChild<QLineEdit*>("unbornSharedRuleLiteral");auto *keep=d->findChild<QCheckBox*>("unbornSharedRuleAuditedHookConsent");auto *consent=d->findChild<QCheckBox*>("unbornSharedRuleConsent");auto *go=d->findChild<QPushButton*>("unbornSharedRuleRun");if(literal&&keep&&consent&&go){ok &= !keep->isChecked();literal->setText("local.properties");keep->setChecked(true);consent->setChecked(true);ok &= go->isEnabled();progress(5,"shared-rule candidate review");post(go);return;}}
                if(phase==1&&d->objectName()=="unbornStageReadConsent"){auto *m=qobject_cast<QMessageBox*>(d);auto *keep=d->findChild<QCheckBox*>("unbornStageAuditedHookConsent");if(!m||!keep){fail("audited presence consent controls absent");return;}ok &= !keep->isChecked()&&m->defaultButton()==m->button(QMessageBox::Cancel);keep->setChecked(true);progress(2,"explicit fixed-hook presence consent");post(m->button(QMessageBox::Yes));return;}
                if(phase==2&&d->objectName()=="unbornStageSelectionDialog"){auto *rows=d->findChild<QTableWidget*>("unbornStageRows");auto *projection=d->findChild<QTableWidget*>("unbornStageProjectedRows");auto *go=d->findChild<QPushButton*>("unbornStageReviewRun");if(rows&&projection&&go){if(rows->rowCount()!=initial){fail("audited exact row count mismatch");return;}if(path=="application.yml")ok &= rows->item(4,1)&&rows->item(4,1)->text().contains(QStringLiteral("敏感"));rows->selectionModel()->select(QItemSelection(rows->model()->index(removing?4:0,0),rows->model()->index(removing?4:result-1,1)),QItemSelectionModel::ClearAndSelect|QItemSelectionModel::Rows);ok &= projection->rowCount()==result&&go->isEnabled()&&read(".git/index")==old&&read("application.yml")==live;
                    if(ok&&path=="application.yml")ok &= captureCommonFixture(d,removing?"GD-220-selected-masked-removal":"GD-219-selected-five-of-seven");progress(3,"exact selected rows");post(go);return;}}
                if(phase==3&&d->objectName()=="unbornStageMaskedConsent"){ok &= path=="application.yml";progress(4,"masked row consent");post(qobject_cast<QMessageBox*>(d)->button(QMessageBox::Yes));return;}
                if((phase==3||phase==4)&&d->objectName()=="unbornStageNewBlobReviewConsent"){ok &= phase==4||path!="application.yml";progress(5,"private new blob consent");post(qobject_cast<QMessageBox*>(d)->button(QMessageBox::Yes));return;}
                if(phase==5&&d->objectName()=="unbornStageCandidateDialog"){auto *rows=d->findChild<QTableWidget*>("unbornStageCandidateRows");auto *box=d->findChild<QLineEdit*>("unbornStageVault");auto *consent=d->findChild<QCheckBox*>("unbornStageBackupConsent");auto *go=d->findChild<QPushButton*>("unbornStageBackupRun");if(rows&&box&&consent&&go){ok &= rows->rowCount()==result&&read(".git/index")==old&&read("application.yml")==live&&read(".git/hooks/commit-msg")==hook;box->setText(vault.path());consent->setChecked(true);progress(6,"independent durable backup");post(go);return;}}
                if(phase==6&&d->objectName()=="unbornStageBackupDialog"){auto *consent=d->findChild<QCheckBox*>("unbornStageFinalConsent");auto *blob=d->findChild<QCheckBox*>("unbornStageNewBlobFinalConsent");auto *go=d->findChild<QPushButton*>("unbornStageConfirmRun");if(consent&&blob&&go){ok &= read(".git/index")==old;consent->setChecked(true);if(blob->isVisible())blob->setChecked(true);ok &= go->isEnabled();progress(7,"final exact index/object consent");post(go);return;}}
                if(phase==7&&d->objectName()=="unbornStageFinalConfirm"){progress(8,"native CAS final confirmation");post(qobject_cast<QMessageBox*>(d)->button(QMessageBox::Yes));return;}
                if(phase==8&&d->objectName()=="unbornStageResultDialog"){auto *label=d->findChild<QLabel*>("unbornStageResult");if(label){ok &= label->text().contains(QStringLiteral("实际索引已独立读回"))&&read("application.yml")==live&&read(".git/HEAD")==head&&!QFileInfo::exists(absolute(".git/refs/heads/main"));
                    if(shared){ok &= gitRead({"show",":.gitignore"})==rule;if(ok)ok &= captureCommonFixture(d,"GD-218-actual-rule-staged");}
                    if(path=="application.yml"){ok &= gitRead({"show",":application.yml"})==(removing?first4:first5);if(ok)ok &= captureCommonFixture(d,removing?"GD-220-actual-four-retained":"GD-219-actual-five-staged");}auto *close=d->findChild<QPushButton*>("unbornStageResultClose");if(!close||!close->isEnabled()){fail("actual audited result close absent");return;}progress(9,"native index readback observed");post(close);return;}}
                fail("unexpected actual audited staging modal");
            });
            auto *entry=shared?w.unbornSharedRuleOpen_:removing?w.unbornUnstageOpen_:w.unbornStageOpen_;QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&entry->isEnabled(),30000);timer.start();QVERIFY(postModal(entry,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!issue.isEmpty()||(phase==9&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),110000);timer.stop();QVERIFY2(issue.isEmpty(),qPrintable(issue));QVERIFY(ok);QCOMPARE(read(".git/HEAD"),head);QVERIFY(!QFileInfo::exists(absolute(".git/refs/heads/main")));QCOMPARE(read("application.yml"),live);QCOMPARE(read(".git/hooks/commit-msg"),hook);
        };
        stageFile("README.md",16,16,false,false);QCOMPARE(gitRead({"show",":README.md"}),readme);
        // GD218: real file chooser, real external private vault chooser, no
        // prewritten rule and no shell-assisted staging.
        QTemporaryDir ignoreVault;QVERIFY(ignoreVault.isValid());QVERIFY(QFile::setPermissions(ignoreVault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto indexBeforeRule=read(".git/index");const auto treeBeforeRule=w.repo_.tree_id();int ignorePhase=0;bool ignoreOk=true;QString ignoreIssue;FixtureFileChooser ignoreFilePicker,ignoreVaultPicker;QTimer ignoreTimer;ignoreTimer.setInterval(15);QElapsedTimer ignoreElapsed;ignoreElapsed.start();
        auto ignoreFail=[&](const QString &why){if(ignoreIssue.isEmpty()){ignoreIssue=why+"; "+fixtureModalState(w,ignorePhase);qWarning().noquote()<<"GD218:"<<ignoreIssue;}ignoreOk=false;unwindFixtureModals();};
        auto ignoreProgress=[&](int next,const char *action){qInfo().noquote()<<"GD218"<<ignorePhase<<action;ignorePhase=next;};
        QTimer ignoreWatchdog;ignoreWatchdog.setSingleShot(true);connect(&ignoreWatchdog,&QTimer::timeout,&w,[&]{ignoreFail("independent shared-rule modal watchdog");});
        connect(&ignoreTimer,&QTimer::timeout,&w,[&]{if(ignoreIssue.isEmpty()&&ignoreElapsed.elapsed()>95000)ignoreFail("shared-rule modal watchdog");if(!ignoreIssue.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(ignorePhase==0){auto *pick=d->findChild<QPushButton*>("ordinaryIgnorePickFile");auto *keep=d->findChild<QCheckBox*>("ordinaryIgnoreAuditedHookConsent");if(pick&&keep){ignoreOk &= !keep->isChecked();keep->setChecked(true);ignoreProgress(1,"open exact source picker");post(pick);return;}}
            if(ignorePhase==1)if(auto *f=qobject_cast<QFileDialog*>(d);f&&f->objectName()=="ordinaryIgnoreFilePicker"){if(!ignoreFilePicker.drive(f,absolute("local.properties"),false,&w,[&]{ignoreProgress(2,"exact source accepted");},[&]{ignoreFail("shared-rule source path mismatch");}))ignoreFail("shared-rule source picker did not accept");return;}
            if(ignorePhase==2){auto *pick=d->findChild<QPushButton*>("ordinaryIgnorePickVault");auto *literal=d->findChild<QLineEdit*>("ordinaryIgnoreLiteralPath");if(pick&&literal){ignoreOk &= literal->text()=="local.properties";ignoreProgress(3,"open exact private vault picker");post(pick);return;}}
            if(ignorePhase==3)if(auto *f=qobject_cast<QFileDialog*>(d);f&&f->objectName()=="ordinaryIgnoreVaultPicker"){if(!ignoreVaultPicker.drive(f,ignoreVault.path(),true,&w,[&]{ignoreProgress(4,"exact vault accepted");},[&]{ignoreFail("shared-rule vault path mismatch");}))ignoreFail("shared-rule vault picker did not accept");return;}
            if(ignorePhase==4){auto *go=d->findChild<QPushButton*>("ordinaryIgnorePrepare");auto *text=d->findChild<QPlainTextEdit*>("ordinaryIgnoreExactRule");if(go&&text){ignoreOk &= go->isEnabled()&&text->toPlainText()==QString::fromUtf8(rule)&&read(".git/index")==indexBeforeRule&&!QFileInfo::exists(absolute(".gitignore"));
                if(ignoreOk)ignoreOk &= captureCommonFixture(d,"GD-218-actual-rule-editor");ignoreProgress(5,"actual rule preview");post(go);return;}}
            if(ignorePhase==5&&d->objectName()=="ordinaryIgnoreFinalConfirm"){ignoreOk &= read(".git/index")==indexBeforeRule&&!QFileInfo::exists(absolute(".gitignore"));ignoreProgress(6,"actual missing-only rule confirm");post(qobject_cast<QMessageBox*>(d)->button(QMessageBox::Yes));return;}
            if(ignorePhase==6&&d->objectName()=="ordinaryIgnoreActualResult"){
                auto *box=qobject_cast<QMessageBox*>(d);auto *close=box?box->button(QMessageBox::Close):nullptr;
                if(!box||!close||!close->isEnabled()||!close->isVisible()||!box->text().contains(QStringLiteral("实际 Git 命中核验通过"))){ignoreFail("actual missing-only creation result or Close control mismatch");return;}
                ignoreProgress(7,"actual rule result readback; close and await same-repository Open");if(!postModal(close,"click"))ignoreFail("cannot queue actual rule result Close");return;
            }
        });
        auto *ignore=w.findChild<QPushButton*>("ordinaryIgnoreCreate");QVERIFY(ignore);QTRY_VERIFY(ignore->isEnabled());ignoreWatchdog.start(100000);ignoreTimer.start();QVERIFY(postModal(ignore,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!ignoreIssue.isEmpty()||(ignorePhase==7&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,ignorePhase)),110000);ignoreTimer.stop();ignoreWatchdog.stop();QVERIFY2(ignoreIssue.isEmpty(),qPrintable(ignoreIssue));QVERIFY(ignoreOk);QCOMPARE(read(".gitignore"),rule);QCOMPARE(read(".git/index"),indexBeforeRule);QVERIFY(!(QFileInfo(absolute(".gitignore")).permissions()&(QFile::ReadGroup|QFile::WriteGroup|QFile::ReadOther|QFile::WriteOther)));
        // A successful GD218 result explicitly reopens the selected repository.
        // Open returns to history and clears the staged snapshot. Do not bypass
        // the disabled shared-rule entry or reuse the old selection: navigate
        // the actual workspace, obtain a fresh same-tree staged readback.
        QTRY_VERIFY2_WITH_TIMEOUT(w.hasRepo_&&!w.active_&&w.repo_.tree_id()==treeBeforeRule&&w.repo_.head_oid().empty()&&w.pages_->currentWidget()==w.historyPage_,qPrintable(fixtureModalState(w,ignorePhase)),30000);
        qInfo().noquote()<<"GD218 phase7 actual same-repository Open complete; navigate workspace for fresh index";
        QVERIFY(w.workspaceNav_->isEnabled());QVERIFY(postModal(w.workspaceNav_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!w.active_&&w.pages_->currentWidget()==w.workspacePage_&&w.stagedList_.snapshot_id().size()==64&&w.stagedList_.tree_id()==treeBeforeRule&&w.stagedList_.head_oid().empty()&&w.unbornSharedRuleOpen_->isVisible()&&w.unbornSharedRuleOpen_->isEnabled(),qPrintable(fixtureModalState(w,ignorePhase)),30000);
        QCOMPARE(w.stagedList_.files_size(),1);QCOMPARE(gitRead({"show",":README.md"}),readme);QCOMPARE(read(".git/index"),indexBeforeRule);QCOMPARE(read(".gitignore"),rule);
        qInfo().noquote()<<"GD218 phase7 fresh staged snapshot verified; enter shared-rule stage";
        stageFile(".gitignore",1,1,false,true);QCOMPARE(gitRead({"show",":.gitignore"}),rule);stageFile("application.yml",7,5,false,false);QCOMPARE(gitRead({"show",":application.yml"}),first5);stageFile("application.yml",5,4,true,false);QCOMPARE(gitRead({"show",":application.yml"}),first4);
        QCOMPARE(read("local.properties"),kept);const auto before=snapshot();QVERIFY(!before.isEmpty());QCOMPARE(w.stagedList_.files_size(),3);
        // Actual commit-review route opens the separate ordinary first dialog;
        // presence consent cannot implicitly authorize script execution.
        int commitPhase=0;bool commitOk=true;QString commitIssue;QTimer commitTimer;commitTimer.setInterval(15);QElapsedTimer commitElapsed;commitElapsed.start();
        auto commitFail=[&](const QString &why){if(commitIssue.isEmpty()){commitIssue=why+"; "+fixtureModalState(w,commitPhase);qWarning().noquote()<<"audited commit:"<<commitIssue;}commitOk=false;unwindFixtureModals();};
        auto commitProgress=[&](int next,const char *action){qInfo().noquote()<<"audited commit"<<commitPhase<<action;commitPhase=next;};
        connect(&commitTimer,&QTimer::timeout,&w,[&]{if(commitIssue.isEmpty()&&commitElapsed.elapsed()>150000)commitFail("audited commit modal watchdog");if(!commitIssue.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(commitPhase==0)if(auto *input=qobject_cast<QInputDialog*>(d)){input->setTextValue("initial import");commitProgress(1,"initial commit draft");postModal(input,"accept");return;}
            if(commitPhase==1){if(auto *go=d->findChild<QPushButton*>("ordinaryFirstMultiReviewOpen")){commitProgress(2,"strict first commit review");post(go);return;}}
            if(commitPhase==2||commitPhase==5){auto *four=d->findChild<QCheckBox*>("ordinaryFirstFourScope");auto *audit=d->findChild<QCheckBox*>("ordinaryFirstAuditedHookScope");auto *keep=d->findChild<QLineEdit*>("ordinaryFirstFourKeptPath");auto *name=d->findChild<QLineEdit*>("ordinaryFirstAuthor");auto *email=d->findChild<QLineEdit*>("ordinaryFirstEmail");auto *msg=d->findChild<QPlainTextEdit*>("ordinaryFirstMessage");auto *consent=d->findChild<QCheckBox*>("ordinaryFirstConsent");auto *go=d->findChild<QPushButton*>("ordinaryFirstPlanRun");auto *result=d->findChild<QLabel*>("ordinaryFirstReviewResult");if(four&&audit&&keep&&name&&email&&msg&&consent&&go&&result){if(commitPhase==2){commitOk &= !audit->isChecked();four->setChecked(true);keep->setText("local.properties");audit->setChecked(true);name->setText("Fixture Author");email->setText("fixture@example.invalid");commitOk &= msg->toPlainText()=="initial import";}else{if(!result->text().contains(QStringLiteral("退出码 1")))return;commitOk &= snapshot()==before&&result->text().contains(QStringLiteral("未创建提交"))&&!QFileInfo::exists(absolute(".git/refs/heads/main"));
                    if(commitOk)commitOk &= captureCommonFixture(d,"GD-222-native-hook-rejection");msg->setPlainText("chore: initial import");}consent->setChecked(true);commitOk &= go->isEnabled();commitProgress(commitPhase==2?3:6,"independent audited candidate");post(go);return;}}
            if(commitPhase==3||commitPhase==6){auto *go=d->findChild<QPushButton*>("ordinaryFirstConfirmRun");auto *result=d->findChild<QLabel*>("ordinaryFirstReviewResult");if(go&&result&&go->isEnabled()){commitOk &= result->text().contains(QStringLiteral("尚未执行"))&&result->text().contains(QStringLiteral("独立恢复已核验"))&&snapshot()==before;
                if(commitOk&&commitPhase==3)commitOk &= captureCommonFixture(d,"GD-221-audited-first-plan");commitProgress(commitPhase==3?4:7,"actual candidate confirm");post(go);return;}}
            if((commitPhase==4||commitPhase==7)&&d->objectName()=="ordinaryFirstFinalConfirm"){auto *m=qobject_cast<QMessageBox*>(d);commitOk &= m->defaultButton()==m->button(QMessageBox::No);commitProgress(commitPhase==4?5:8,"explicit audited hook run consent");post(m->button(QMessageBox::Yes));return;}
            if(commitPhase==8){auto *result=d->findChild<QLabel*>("ordinaryFirstReviewResult");auto *close=d->findChild<QPushButton*>("ordinaryFirstClose");if(result&&close&&result->text().contains(QStringLiteral("首次提交已实际核验"))){commitOk &= result->text().contains(QStringLiteral("退出码 0"))&&gitRead({"rev-list","--count","HEAD"})==QByteArray("1\n")&&gitRead({"log","-1","--format=%s"})==QByteArray("chore: initial import\n")&&gitRead({"ls-tree","--name-only","HEAD"})==QByteArray(".gitignore\nREADME.md\napplication.yml\n")&&gitRead({"show","HEAD:application.yml"})==first4&&gitRead({"show","HEAD:README.md"})==readme&&gitRead({"show","HEAD:.gitignore"})==rule&&read("application.yml")==live&&read("local.properties")==kept&&read(".git/hooks/commit-msg")==hook&&read(".git/index")==before.value(".git/index");
                if(commitOk)commitOk &= captureCommonFixture(d,"GD-223-actual-corrected-first-commit");commitProgress(9,"actual corrected commit readback");post(close);return;}}
        });
        QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.commitReview_->isEnabled(),30000);commitTimer.start();QVERIFY(postModal(w.commitReview_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!commitIssue.isEmpty()||(commitPhase==9&&!w.active_&&!w.repo_.head_oid().empty()&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,commitPhase)),165000);commitTimer.stop();QVERIFY2(commitIssue.isEmpty(),qPrintable(commitIssue));QVERIFY(commitOk);
        QCOMPARE(gitRead({"rev-list","--count","HEAD"}),QByteArray("1\n"));QCOMPARE(gitRead({"log","-1","--format=%s"}),QByteArray("chore: initial import\n"));QCOMPARE(gitRead({"ls-tree","--name-only","HEAD"}),QByteArray(".gitignore\nREADME.md\napplication.yml\n"));QCOMPARE(gitRead({"show","HEAD:application.yml"}),first4);QCOMPARE(gitRead({"show","HEAD:README.md"}),readme);QCOMPARE(gitRead({"show","HEAD:.gitignore"}),rule);QCOMPARE(read("application.yml"),live);QCOMPARE(read("local.properties"),kept);QCOMPARE(read(".git/hooks/commit-msg"),hook);QCOMPARE(read(".git/index"),before.value(".git/index"));QVERIFY(!QFileInfo::exists(absolute("HOOK_RAN")));
    }

    void ordinaryPrivateStageRealCandidate_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void ordinaryPrivateStageRealCandidate(){
        QVERIFY(git({"config","core.autocrlf","false"}));
        QVERIFY(write("focus.txt","first index\nkeep\nlast index\n"));QVERIFY(git({"add","focus.txt"}));
        QVERIFY(write("focus.txt","first live\nkeep\nlast live\n"));
        const auto index=read(".git/index"),live=read("focus.txt");MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.worktreeOpen_->isEnabled(),30000);
        window.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        auto *files=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");auto *entry=window.worktreePane_->findChild<QPushButton*>("worktreeRawOnly");
        QVERIFY(files&&entry);files->selectRow(0);QTRY_VERIFY(entry->isEnabled());
        int prompts=0;bool shown=false,valid=true;QString result;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *prompt=qobject_cast<QMessageBox*>(d);prompt&&(prompt->objectName()=="rawWorktreeConsent"||prompt->objectName()=="ordinaryStageBuildConsent")){
                ++prompts;valid &= prompt->defaultButton()==prompt->button(QMessageBox::Cancel);prompt->button(QMessageBox::Yes)->click();return;
            }
            if(auto *button=d->findChild<QPushButton*>("ordinaryStageCandidateOpen")){valid &= button->isEnabled();button->click();return;}
            if(auto *rows=d->findChild<QTableWidget*>("ordinaryStageSelectionRows")){
                valid &= rows->rowCount()==4;rows->setCurrentCell(0,0);
                auto *block=d->findChild<QPushButton*>("ordinaryStageSelectBlock");auto *build=d->findChild<QPushButton*>("ordinaryStageBuild");
                valid &= block&&build;if(block&&build){block->click();valid &= rows->selectionModel()->selectedRows().size()==2&&build->isEnabled();build->click();}else d->reject();return;
            }
            if(auto *status=d->findChild<QLabel*>("ordinaryStageCandidateResult")){
                auto *rows=d->findChild<QTableWidget*>("ordinaryStageCandidateRows");valid &= rows&&rows->rowCount()==3&&rows->item(0,2)->text()=="first live"&&rows->item(2,2)->text()=="last index";
                result=status->text();shown=true;d->accept();
            }
        });
        timer.start();entry->click();QTRY_VERIFY_WITH_TIMEOUT(shown&&!window.active_,30000);timer.stop();
        QVERIFY(valid&&prompts==3&&result.contains(QStringLiteral("未选差异行：2"))&&result.contains(QStringLiteral("实际私有 Git 对象")));
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),live);
    }

    void ordinaryRawSelectedConsent_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void ordinaryRawSelectedConsent(){
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(write("focus.txt","ordinary live\ntoken=HIDE_THIS\n"));
        const auto index=read(".git/index"),live=read("focus.txt");MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.worktreeOpen_->isEnabled(),30000);
        window.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        auto *table=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");auto *button=window.worktreePane_->findChild<QPushButton*>("worktreeRawOnly");
        auto *attested=window.worktreePane_->findChild<QPushButton*>("worktreeOpenTracked");QVERIFY(table&&button&&attested&&!attested->isVisible());
        table->selectRow(0);QTRY_VERIFY(button->isEnabled());
        int stage=0,prompts=0,results=0;bool valid=true;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *prompt=qobject_cast<QMessageBox*>(d);prompt&&prompt->objectName()=="rawWorktreeConsent"){
                ++prompts;valid &= prompt->text().contains("focus.txt")&&prompt->defaultButton()==prompt->button(QMessageBox::Cancel);
                prompt->button(stage==0?QMessageBox::Cancel:QMessageBox::Yes)->click();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("rawWorktreeRows")){
                bool before=false,after=false,masked=false;
                for(int i=0;i<rows->rowCount();++i){const auto t=rows->item(i,3)->text();before|=t=="index";after|=t=="ordinary live";masked|=t.contains(QStringLiteral("敏感内容"));valid &= !t.contains("HIDE_THIS");}
                valid &= before&&after&&masked;results++;d->accept();
            }
        });
        timer.start();button->click();QTRY_VERIFY_WITH_TIMEOUT(prompts==1&&!window.active_,30000);QCOMPARE(results,0);
        stage=1;button->click();QTRY_VERIFY_WITH_TIMEOUT(prompts==2&&results==1&&!window.active_,30000);
        stage=2;button->click();table->clearSelection();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(prompts,2);QCOMPARE(results,1);timer.stop();QVERIFY(valid);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),live);
    }
    void ordinaryTwoLayerSelectedAndStaleEpoch_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void ordinaryTwoLayerSelectedAndStaleEpoch(){
        QVERIFY(git({"config","core.autocrlf","false"}));
        QVERIFY(write("focus.txt","live GD021\nkeep\n"));
        QVERIFY(write("z-other.txt","other\n"));QVERIFY(git({"add","z-other.txt"}));
        const auto index=read(".git/index"),live=read("focus.txt"),other=read("z-other.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.worktreeOpen_->isEnabled(),30000);
        w.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_,30000);
        auto *table=w.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");
        auto *button=w.worktreePane_->findChild<QPushButton*>("worktreeTwoLayerRead");
        QVERIFY(table&&button);QCOMPARE(table->model()->rowCount(),2);
        table->selectRow(0);QTRY_VERIFY(button->isEnabled());
        int stage=0,consents=0,results=0;bool valid=true,captured=false;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(auto *prompt=qobject_cast<QMessageBox*>(dialog);prompt&&prompt->objectName()=="ordinaryTwoLayerConsent"){
                ++consents;valid &= prompt->text().contains("focus.txt")&&prompt->defaultButton()==prompt->button(QMessageBox::Cancel);
                if(stage==1){const auto epoch=w.worktreePane_->selectionEpoch();table->selectRow(1);table->selectRow(0);valid &= w.worktreePane_->selectionEpoch()>epoch;}
                prompt->button(QMessageBox::Yes)->click();return;
            }
            if(auto *states=dialog->findChild<QTableWidget*>("ordinaryTwoLayerStates")){
                auto *left=dialog->findChild<QTableWidget*>("ordinaryTwoLayerHeadRows");auto *right=dialog->findChild<QTableWidget*>("ordinaryTwoLayerLiveRows");
                auto *tabs=dialog->findChild<QTabWidget*>("ordinaryTwoLayerTabs");
                valid &= states->rowCount()==1&&states->columnCount()==2&&states->item(0,0)->text().contains(QStringLiteral("差异"))&&states->item(0,1)->text().contains(QStringLiteral("差异"));
                if(left&&right&&tabs){
                    bool head=false,indexLeft=false,indexRight=false,work=false;
                    for(int i=0;i<left->rowCount();++i){const auto v=left->item(i,3)->text();head|=v=="head";indexLeft|=v=="index";valid &= v!="live GD021";}
                    for(int i=0;i<right->rowCount();++i){const auto v=right->item(i,3)->text();indexRight|=v=="index";work|=v=="live GD021";valid &= v!="head";}
                    tabs->setCurrentIndex(0);tabs->setCurrentIndex(1);valid &= head&&indexLeft&&indexRight&&work&&tabs->count()==2;
                }else valid=false;
                if(valid&&stage==0&&QString::fromLatin1(QTest::currentDataTag())=="sha1")captured=captureCommonFixture(dialog,"GD-021");
                ++results;dialog->accept();
            }
        });
        timer.start();button->click();QTRY_VERIFY_WITH_TIMEOUT(consents==1&&results==1&&!w.active_,30000);
        QVERIFY(table->model()->index(0,2).data().toString().contains(QStringLiteral("原始")));
        table->selectRow(0);QTRY_VERIFY(button->isEnabled());stage=1;button->click();
        QTRY_VERIFY_WITH_TIMEOUT(consents==2&&!w.active_,30000);QCOMPARE(results,1);timer.stop();QVERIFY(valid);if(QString::fromLatin1(QTest::currentDataTag())=="sha1")QVERIFY(captured);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),live);QCOMPARE(read("z-other.txt"),other);
    }
#endif

    void connectionSecurityShowsActualMaskedHelpersAndExplicitHook(){
        QVERIFY(git({"config","--add","credential.helper","cache --timeout=900"}));
        QVERIFY(git({"config","--add","credential.helper","store --file=private-secret"}));
        QVERIFY(QDir().mkpath(QDir(root_).filePath(".git/hooks")));QFile h(QDir(root_).filePath(".git/hooks/pre-commit"));QVERIFY(h.open(QIODevice::WriteOnly));h.write("echo fixture > hook-forbidden\n");h.close();
        const auto before=read(".git/config");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int mode=0;bool seen=false,helpersCapture=false,hookCapture=false;QTimer driver;driver.setInterval(30);connect(&driver,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *selector=d->findChild<QComboBox*>("connectionSecurityMode")){
                selector->setCurrentIndex(mode);if(mode==2){auto *read=d->findChild<QCheckBox*>("securityHookRead");if(read)read->setChecked(true);}
                if(auto *go=d->findChild<QPushButton*>("connectionSecurityCheck")){go->click();return;}
            }
            if(mode==0){auto *t=d->findChild<QTableWidget*>("securityHelpers");if(t){
                seen=t->rowCount()==2&&t->item(0,3)->text().contains("900")&&!t->item(1,3)->text().contains("private-secret");
                bool masked=seen;for(int r=0;r<t->rowCount();++r)for(int c=0;c<t->columnCount();++c)masked&=t->item(r,c)&&!t->item(r,c)->text().contains("private-secret");
                for(auto *l:d->findChildren<QLabel*>())masked&=!l->text().contains("private-secret");
                if(masked)helpersCapture=captureCommonFixture(d,"GD-164");d->accept();
            }}
            else if(auto *t=d->findChild<QTextEdit*>("securityHookText")){seen=t->toPlainText().contains("echo fixture");if(seen&&t->isReadOnly())hookCapture=captureCommonFixture(d,"GD-167");d->accept();}
        });
        driver.start();w.connectionSecurity_->click();QTRY_VERIFY_WITH_TIMEOUT(seen&&!w.active_,30000);seen=false;mode=2;w.connectionSecurity_->click();QTRY_VERIFY_WITH_TIMEOUT(seen&&!w.active_,30000);driver.stop();QVERIFY(helpersCapture&&hookCapture);
        QCOMPARE(read(".git/config"),before);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("hook-forbidden")));
    }
    void actualEnvironmentRecheckPreservesRepositoryAndDiscardsOldResult(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto tree=window.repo_.tree_id();const auto index=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt");
        int step=0;bool detected=false,cleared=false,missing=false,raw=false,captured=false;QString problem;QPointer<QMessageBox> trust;QElapsedTimer deadline;deadline.start();QTimer driver;driver.setInterval(20);
        connect(&driver,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="environment fixture watchdog: "+fixtureModalState(window,step);
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,step);unwindFixtureModals();};
            if(auto *m=qobject_cast<QMessageBox*>(d)){
                if(trust==m)return;if((step!=1&&step!=4)||!identifiedMessage(m,"environmentGitTrustConsent",QStringLiteral("确认运行可信 Git"))||
                    m->icon()!=QMessageBox::Question||!m->text().contains(QFileInfo(git_).canonicalFilePath())||
                    !m->text().contains(QStringLiteral("不会打开仓库，也不会运行外部工具"))||
                    !m->button(QMessageBox::Cancel)||m->defaultButton()!=m->button(QMessageBox::Cancel)){fail("unexpected environment confirmation");return;}
                trust=m;auto *yes=m->button(QMessageBox::Yes);if(!yes||!yes->isEnabled()){fail("missing actual Git trust approval");return;}step=step==1?2:5;if(!postModal(yes,"click"))fail("cannot queue actual Git trust approval");return;
            }
            auto *path=d->findChild<QLineEdit*>("envGitPath");auto *button=d->findChild<QPushButton*>("envRecheck");auto *table=d->findChild<QTableWidget*>("envCapabilities");auto *status=d->findChild<QLabel*>("envStatus");auto *rawButton=d->findChild<QPushButton*>("envRaw");
            if(!path||!button||!table||!status||!rawButton){fail("actual environment controls absent");return;}
            if(step==0){path->setText(git_);step=1;if(!postModal(button,"click"))fail("cannot queue real detection");}
            else if(step==2&&rawButton->isEnabled()){
                detected=table->rowCount()>2&&table->columnCount()==3&&table->item(0,0)&&table->item(0,1)&&table->item(0,2)&&table->item(0,0)->text()=="Git"&&table->item(0,1)->text().startsWith("git version")&&table->item(0,2)->text()==QFileInfo(git_).canonicalFilePath()&&status->text().contains(QStringLiteral("检测完成"));
                if(!detected){fail("actual environment version, executable or capability result mismatch");return;}captured=captureCommonFixture(d,"GD-018");if(!captured){fail("GD018 actual capture failed");return;}
                rawButton->click();auto *output=d->findChild<QTextEdit*>("envOutput");raw=output&&output->isVisible()&&output->isReadOnly();path->setText(temp_.filePath("no-git-here"));cleared=table->rowCount()==0&&!rawButton->isEnabled();step=3;if(!postModal(button,"click"))fail("cannot queue invalid executable check");
            }else if(step==3&&status->text().contains(QStringLiteral("缺失"))){missing=true;path->setText(git_);step=4;if(!postModal(button,"click"))fail("cannot queue second real detection");}
            else if(step==5&&(status->text().contains(QStringLiteral("正在检测"))||status->text().contains(QStringLiteral("检测完成")))){path->setText(temp_.filePath("no-git-here"));step=6;}
            else if(step==6){cleared&=table->rowCount()==0&&!rawButton->isEnabled();step=7;if(!postModal(d,"accept"))fail("cannot queue environment closure");}
        });
        driver.start();QVERIFY(postModal(window.environment_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(step==7&&!window.active_),qPrintable(fixtureModalState(window,step)),35000);driver.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(detected&&cleared&&missing&&raw&&captured);QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);
    }
    void remoteEndpointDraftUsesSelectedRemoteAndMasksAddress(){
        QVERIFY(git({"remote","add","origin","https://private-current.example.invalid/repo"}));
        const auto before=read(".git/config");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool valid=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("编辑选中远端（草稿）")){step=2;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==2&&d->windowTitle()==QStringLiteral("远端地址编辑草稿")){
                auto *op=d->findChild<QComboBox*>("remoteEndpointOperation");auto *value=d->findChild<QLineEdit*>("remoteEndpointValue");if(!op||!value){d->reject();return;}
                op->setCurrentIndex(op->findData(gitdock::v1::REMOTE_ENDPOINT_REPLACE_PUSH));value->setText("https://private-proposed.example.invalid/repo");
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对地址变更草稿")){step=3;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==3&&d->windowTitle()==QStringLiteral("远端地址草稿复核")){
                QString report;for(auto *l:d->findChildren<QLabel*>())report+=l->text();
                valid=report.contains(QStringLiteral("抓取地址记录：1 → 1"))&&report.contains(QStringLiteral("独立推送地址记录：0 → 1"))&&report.contains("https")&&!report.contains("private-");step=4;d->accept();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(30000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==4&&!window.active_,30000);timer.stop();watchdog.stop();
        QVERIFY(valid);QCOMPARE(read(".git/config"),before);
    }

    void remoteReviewActualLocalTrackingSnapshot(){
        const QString remote=temp_.filePath(QStringLiteral("private local remote %1.git").arg(fixture_));
        const QString source=root_;root_=remote;QVERIFY(QDir().mkdir(root_));
        QVERIFY(git({"init","-q","--template=","--bare","-b","main"}));
        QVERIFY(git({"config","maintenance.auto","false"}));QVERIFY(git({"config","gc.auto","0"}));QVERIFY(git({"config","receive.autogc","false"}));root_=source;
        QVERIFY(git({"remote","add","origin",remote}));QVERIFY(git({"-c","protocol.file.allow=always","push","--set-upstream","origin","main"}));
        const auto before=read(".git/config"),index=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool seen=false,unleaked=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                auto *graph=d->findChild<QLabel*>("remoteReviewGraph");auto *refs=d->findChild<QTableWidget*>("remoteReviewTips");auto *branches=d->findChild<QTableWidget*>("remoteReviewBranches");
                seen=graph&&refs&&branches&&graph->text().contains(QStringLiteral("本地领先 0"))&&graph->text().contains(QStringLiteral("本地落后 0"))&&refs->rowCount()>=1&&branches->rowCount()==1;
                unleaked=true;for(auto *l:d->findChildren<QLabel*>())unleaked&=!l->text().contains("private local remote");step=2;d->accept();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(30000);
        timer.start();window.fetchReview_->click();QTRY_VERIFY_WITH_TIMEOUT(step==2&&!window.active_,30000);timer.stop();watchdog.stop();
        QVERIFY(seen&&unleaked);QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void pushReviewOpensActualObservedLocalAheadAndBlocksSending(){
        const auto remote=temp_.filePath(QStringLiteral("private push fixture %1.git").arg(fixture_));const auto source=root_;root_=remote;QVERIFY(QDir().mkdir(root_));
        QVERIFY(git({"init","-q","--template=","--bare","-b","main"}));QVERIFY(git({"config","receive.autogc","false"}));root_=source;
        QVERIFY(git({"remote","add","origin",remote}));QVERIFY(git({"-c","protocol.file.allow=always","push","--set-upstream","origin","main"}));
        QVERIFY(git({"commit","-qm","ahead fixture"}));const auto before=read(".git/index"),head=read(".git/refs/heads/main"),track=read(".git/refs/remotes/origin/main"),work=read("focus.txt"),config=read(".git/config");
        root_=remote;const auto remoteBefore=read("refs/heads/main");root_=source;
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;bool observed=false,captured=false;QTimer timer;timer.setInterval(25);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(stage==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){auto *table=d->findChild<QTableWidget*>();if(!table||table->rowCount()!=1){d->reject();return;}table->selectRow(0);for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){++stage;b->click();return;}}
            if(stage==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){auto *tabs=d->findChild<QTabWidget*>("remoteReviewTabs");auto *local=d->findChild<QLabel*>("pushReviewLocal");auto *target=d->findChild<QLabel*>("pushReviewObservedTarget");auto *snapshot=d->findChild<QLabel*>("pushReviewSnapshot");auto *send=d->findChild<QPushButton*>("pushReviewExecuteBlocked");
                observed=tabs&&tabs->currentIndex()==3&&local&&local->text().contains(QString::fromUtf8(head).trimmed())&&target&&target->text().contains(QString::fromUtf8(track).trimmed())&&snapshot&&snapshot->text().contains(QStringLiteral("领先 1 / 落后 0"))&&send&&!send->isEnabled();
                if(observed)captured=captureCommonFixture(d,"GD-003");++stage;d->reject();return;
            }d->reject();
        });timer.start();w.pushReview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!w.active_,30000);timer.stop();QVERIFY(observed&&captured);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read(".git/refs/remotes/origin/main"),track);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/config"),config);root_=remote;QCOMPARE(read("refs/heads/main"),remoteBefore);root_=source;
    }
    void selectedLiveRemoteRequiresExplicitConsentAndReadsGeneratedReceiver(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format("sha1");prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        QVERIFY(git({"remote","add","origin","file:///tmp/gitdock-owned-remote-"+workspace+"/receiver.git"}));
        const auto before=read(".git/config"),index=read(".git/index"),head=read(".git/HEAD");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool consentGated=false,observed=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *status=d->findChild<QLabel*>("liveRemoteStatus");observed=status&&status->text().contains("实际尚无 main 提交")&&status->text().contains("未联网")&&!status->text().contains("file://");step=4;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==4&&!window.active_,150000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&observed);QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);
    }

    void selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;OwnedRemoteStatus pushed;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format("sha1");prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();
        Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *command=confirm.mutable_owned_remote_confirm();command->set_plan_id(plan.plan_id());command->set_receipt_digest(plan.receipt_digest());command->set_workspace_id(plan.workspace_id());command->set_challenge(plan.challenge());command->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);
        pushed=last.owned_remote_status();producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        QVERIFY(git({"remote","add","origin","file:///tmp/gitdock-owned-remote-"+workspace+"/receiver.git"}));
        const auto before=read(".git/config"),index=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        quint64 packBytes=0;connect(&window.core_,&CoreClient::response,&window,[&](const Response &r){if(r.has_live_fetch_observation())packBytes=r.live_fetch_observation().pack_bytes();});
        int step=0;bool consentGated=false,packGated=false,observed=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *button=d->findChild<QPushButton*>("liveFetchPreview");if(!consent||!button){d->reject();return;}
                packGated=!button->isEnabled()&&consent->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=4;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==4&&d->windowTitle()==QStringLiteral("实际私有抓取预核验")){
                auto *status=d->findChild<QLabel*>("liveFetchStatus");observed=status&&status->text().contains("实际 Git pack")&&status->text().contains("GitDock Owned")&&status->text().contains("树比较")&&status->text().contains("未写对象/引用/工作区");step=5;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==5&&!window.active_,150000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&packGated&&observed);QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);
        QVERIFY(packBytes>0);
        auto &audit=window.core_.taskAudit();const auto rows=audit.records();
        QString receiveId;int receiveCount=0;for(const auto &row:rows)if(row.action==Request::kLiveFetchPreview&&row.tree==audit.currentTree()){
            ++receiveCount;receiveId=row.id;QCOMPARE(row.state,int(TaskAudit::Completed));
        }
        QCOMPARE(receiveCount,1);QVERIFY(!receiveId.isEmpty());
        // The producer above was an actual local native status, not fabricated
        // remote data. Insert it via the same observer as the owned dialog.
        audit.ownedRemoteSubmitted(workspace,QString::fromLatin1(QByteArray::fromStdString(plan.plan_id()).toHex()),QString::fromStdString(plan.candidate_oid()));
        audit.ownedRemoteObserved(pushed);
        const auto owned=audit.ownedRemoteRecords();QVERIFY(owned.size()==1&&owned[0].verified&&owned[0].task==pushed.task_id());
        const auto reqBefore=window.id_;const auto generationBefore=window.generation_;
        int component=0,phase=0;MaintenanceCaptureDriver driver;QTimer nav;nav.setInterval(15);
        connect(&nav,&QTimer::timeout,&window,[&]{
            auto *d=driver.next(window,phase);if(!d)return;
            if(auto *input=qobject_cast<QInputDialog*>(d)){
                auto *combo=input->findChild<QComboBox*>();if(phase!=0||!combo||combo->count()<4){driver.fail(window,phase,"transfer selector missing");return;}
                combo->setCurrentIndex(component);phase=1;driver.post(window,phase,input,"accept");return;
            }
            if(component==0||component==2){
                auto *table=d->findChild<QTableWidget*>("storageTransferTaskTable");
                auto *detail=d->findChild<QLabel*>("storageTransferTaskDetail");
                auto *receive=d->findChild<QPushButton*>("storageTransferReceive");
                auto *copy=d->findChild<QPushButton*>("storageTransferCopy");
                if(phase!=1||!table||!detail||!receive||!copy||table->rowCount()!=1||!table->item(0,0)||table->item(0,0)->text()!=receiveId){driver.fail(window,phase,"exact existing receive audit row missing");return;}
                table->selectRow(0);
                const bool server=component==2;
                if(receive->isEnabled()!=server||!detail->text().contains(receiveId)||detail->text().contains(workspace)||detail->text().contains("file://")){driver.fail(window,phase,"wrong selected receive scope");return;}
                if(server){
                    if(!detail->text().contains(QStringLiteral("不可观测"))||detail->text().contains(QString::number(packBytes)+QStringLiteral(" 字节"))||
                       !d->windowTitle().startsWith("GD-144")||!receive->isVisible()){driver.fail(window,phase,"invented server observations");return;}
                    // Distinct server-unobservable screen BEFORE expanding same-task local evidence.
                    if(!driver.capture(window,phase,d,"GD-144-server-unobservable"))return;
                    // This action merely changes local record detail in the same dialog.
                    receive->click();
                    if(receive->isEnabled()){driver.fail(window,phase,"same-task readback link not consumed");return;}
                }
                if(!detail->text().contains(QString::number(packBytes)+QStringLiteral(" 字节"))||!detail->text().contains(receiveId)||!detail->text().contains(QStringLiteral("未联网"))){driver.fail(window,phase,"missing exact native local pack observation");return;}
                copy->click();if(QApplication::clipboard()->text()!=receiveId){driver.fail(window,phase,"copy switched transfer task");return;}
                if(!server){
                    if(!d->windowTitle().startsWith("GD-142")||!copy->isVisible()){driver.fail(window,phase,"wrong local receive view");return;}
                    if(!driver.capture(window,phase,d,"GD-142-local-verified-pack"))return;
                }
                phase=2;driver.post(window,phase,d,"reject");return;
            }
            if(phase==1){
                auto *table=d->findChild<QTableWidget*>("ownedRemoteAuditTable");auto *detail=d->findChild<QLabel*>("ownedRemoteAuditDetail");auto *go=d->findChild<QPushButton*>("ownedRemoteAuditRecheck");
                if(!table||!detail||!go||table->rowCount()!=1||!table->item(0,0)||table->item(0,0)->text()!=workspace||table->item(0,1)->text()!=QString::number(pushed.task_id())||!detail->text().contains(QString::fromStdString(plan.candidate_oid()))||!go->isEnabled()){driver.fail(window,phase,"wrong existing local send task");return;}
                if(component==1){
                    if(!d->windowTitle().startsWith("GD-143")||!table->item(0,2)||!table->item(0,2)->text().contains(QStringLiteral("上次读回通过"))||
                       owned[0].observed!=owned[0].candidate||!detail->text().contains(owned[0].observed)||!go->isVisible()){driver.fail(window,phase,"missing actual verified local sender receipt");return;}
                    if(!driver.capture(window,phase,d,"GD-143-local-verified-receipt"))return;
                    phase=2;driver.post(window,phase,d,"reject");return;
                }
                phase=3;driver.post(window,phase,go,"click");return;
            }
            if(phase==3){
                auto *work=d->findChild<QLineEdit*>("ownedRemoteWorkspace");auto *selected=d->findChild<QLineEdit*>("ownedRemotePlanId");auto *confirm=d->findChild<QPushButton*>("ownedRemoteConfirm");auto *verify=d->findChild<QPushButton*>("ownedRemoteResultQuery");
                if(!work||!selected||!confirm||!verify||!work->isReadOnly()||!selected->isReadOnly()||work->text()!=workspace||selected->text()!=owned[0].plan||confirm->isVisible()||!verify->isEnabled()){driver.fail(window,phase,"GD226 selected task did not remain recovery-only");return;}
                // Close without even issuing the optional selected readback.
                phase=2;driver.post(window,phase,d,"reject");return;
            }
            driver.fail(window,phase,"unexpected transport task dialog");
        });
        for(component=0;component<4;++component){
            phase=0;driver.begin();nav.start();QVERIFY(postModal(window.storageCapability_,"click"));
            QTRY_VERIFY2_WITH_TIMEOUT(!driver.problem.isEmpty()||(phase==2&&!window.active_),qPrintable(fixtureModalState(window,phase)),30000);
            nav.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));
            QCOMPARE(window.id_,reqBefore);QCOMPARE(window.generation_,generationBefore);
            const auto after=audit.records();QCOMPARE(after.size(),rows.size());
            for(int i=0;i<rows.size();++i){QCOMPARE(after[i].id,rows[i].id);QCOMPARE(after[i].state,rows[i].state);}
            QCOMPARE(audit.ownedRemoteRecords().size(),owned.size());QCOMPARE(audit.ownedRemoteRecords()[0].sequence,owned[0].sequence);
        }
        QVERIFY(driver.captures==QSet<QString>({"GD-142-local-verified-pack","GD-143-local-verified-receipt","GD-144-server-unobservable"}));
        // GD145's policy refusal has no genuine observation in this fixture;
        // do not duplicate GD143's verified local sender screenshot as GD145.
        QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);

    }

    void ordinaryControlledFetchProfilePublishesOnlyTrackingAfterThirdConsent(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_fetch_profile()->set_object_format("sha1");prepare.mutable_owned_fetch_profile()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();
        Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *command=confirm.mutable_owned_remote_confirm();command->set_plan_id(plan.plan_id());command->set_receipt_digest(plan.receipt_digest());command->set_workspace_id(plan.workspace_id());command->set_challenge(plan.challenge());command->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);
        producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        const QString ordinary="/tmp/gitdock-owned-remote-"+workspace+"/source";
        auto sourceRead=[&](const QString &name){QFile f(QDir(ordinary).filePath(name));if(!f.open(QIODevice::ReadOnly))return QByteArray();return f.readAll();};
        const auto before=sourceRead(".git/config"),index=sourceRead(".git/index"),head=sourceRead(".git/HEAD"),work=sourceRead("draft.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=ordinary;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool consentGated=false,packGated=false,publishGated=false,observed=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *button=d->findChild<QPushButton*>("liveFetchPreview");if(!consent||!button){d->reject();return;}
                packGated=!button->isEnabled()&&consent->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=4;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==4&&d->windowTitle()==QStringLiteral("实际私有抓取预核验")){
                auto *button=d->findChild<QPushButton*>("liveFetchPublishPrepare");if(!button||!button->isEnabled()){d->reject();return;}step=5;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==5&&d->windowTitle()==QStringLiteral("固定跟踪引用发布 · 独立确认")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchPublishConsent");auto *button=d->findChild<QPushButton*>("liveFetchPublishConfirm");if(!consent||!button){d->reject();return;}
                publishGated=!button->isEnabled()&&!QFileInfo::exists(QDir(ordinary).filePath(".git/refs/remotes/owned/main"))&&QFileInfo::exists(QDir(ordinary).filePath("../fetch-publication-enrollment"));
                consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=6;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==6&&d->windowTitle()==QStringLiteral("固定本地跟踪发布核验")){
                auto *status=d->findChild<QLabel*>("liveFetchPublicationStatus");observed=status&&status->text().contains("已实际核验固定本地跟踪引用");step=7;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==7&&!window.active_,150000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&packGated&&publishGated&&observed);QCOMPARE(sourceRead(".git/config"),before);QCOMPARE(sourceRead(".git/index"),index);QCOMPARE(sourceRead(".git/HEAD"),head);QCOMPARE(sourceRead("draft.txt"),work);QCOMPARE(sourceRead(".git/refs/remotes/owned/main").trimmed(),QByteArray::fromStdString(plan.candidate_oid()));
    }

    void ordinarySelectedRepositoryApprovesExternalVaultAndPublishesNativeLock(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format("sha1");prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();
        Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *command=confirm.mutable_owned_remote_confirm();command->set_plan_id(plan.plan_id());command->set_receipt_digest(plan.receipt_digest());command->set_workspace_id(plan.workspace_id());command->set_challenge(plan.challenge());command->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);
        producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        QTemporaryDir ordinaryDir(temp_.filePath("ordinary-selected-XXXXXX"));QVERIFY(ordinaryDir.isValid());const QString ordinary=ordinaryDir.path();
        struct RestoreRoot{QString &target;QString saved;~RestoreRoot(){target=saved;}} restoreRoot{root_,root_};root_=ordinary;
        QVERIFY(git({"init","-q","-b","main"}));
        const QString receiver="/tmp/gitdock-owned-remote-"+workspace+"/receiver.git";
        QVERIFY(git({"-c","protocol.file.allow=always","fetch","--no-tags","--no-write-fetch-head",receiver,QString::fromStdString(plan.candidate_oid())}));
        QVERIFY(git({"update-ref","refs/heads/main",QString::fromStdString(plan.candidate_oid())}));
        QVERIFY(git({"config","core.logAllRefUpdates","false"}));
        QVERIFY(git({"remote","add","origin","file://"+receiver}));
        auto sourceRead=[&](const QString &name){QFile f(QDir(ordinary).filePath(name));if(!f.open(QIODevice::ReadOnly))return QByteArray();return f.readAll();};
        const auto before=sourceRead(".git/config"),index=sourceRead(".git/index"),head=sourceRead(".git/HEAD"),work=sourceRead("draft.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=ordinary;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool consentGated=false,packGated=false,publishGated=false,observed=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *button=d->findChild<QPushButton*>("liveFetchPreview");if(!consent||!button){d->reject();return;}
                packGated=!button->isEnabled()&&consent->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=4;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==4&&d->windowTitle()==QStringLiteral("实际私有抓取预核验")){
                auto *vault=d->findChild<QCheckBox*>("ordinaryVaultConsent");auto *button=d->findChild<QPushButton*>("ordinaryTrackingPrepare");if(!vault||!button||!vault->isEnabled()||button->isEnabled()){d->reject();return;}
                vault->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=5;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==5&&d->windowTitle()==QStringLiteral("普通仓库固定跟踪 · 独立确认")){
                auto *consent=d->findChild<QCheckBox*>("ordinaryTrackingConsent");auto *button=d->findChild<QPushButton*>("ordinaryTrackingConfirm");if(!consent||!button){d->reject();return;}
                QDir vault("/tmp/gitdock-owned-remote-"+workspace);
                publishGated=!button->isEnabled()&&!QFileInfo::exists(QDir(ordinary).filePath(".git/refs/remotes/origin/main"))&&!vault.entryList({"ordinary-tracking-*.enrollment"},QDir::Files).isEmpty();
                consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=6;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==6&&d->windowTitle()==QStringLiteral("普通仓库固定跟踪核验")){
                auto *status=d->findChild<QLabel*>("ordinaryTrackingStatus");observed=status&&status->text().contains("已实际核验固定 tracking");step=7;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==7&&!window.active_,150000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&packGated&&publishGated&&observed);QCOMPARE(sourceRead(".git/config"),before);QCOMPARE(sourceRead(".git/index"),index);QCOMPARE(sourceRead(".git/HEAD"),head);QCOMPARE(sourceRead("draft.txt"),work);QCOMPARE(sourceRead(".git/refs/remotes/origin/main").trimmed(),QByteArray::fromStdString(plan.candidate_oid()));
    }

    void pinnedFlow04StaleImportAndFreshComparison_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow04StaleImportAndFreshComparison(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict disposable local receiver profile requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);QString workspace;struct Cleanup{QString &id;~Cleanup(){if(!QRegularExpression("^[A-Za-z0-9]{16}$").match(id).hasMatch())return;QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&QFileInfo(d.path()).isDir()&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};OwnedRemotePlan enrollment;
        {CoreClient c;Response last;connect(&c,&CoreClient::response,&c,[&](const Response&r){last=r;});c.start();QTRY_VERIFY_WITH_TIMEOUT(c.ready(),15000);Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(c.send(hello));QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);Request prep;prep.set_request_id(2);prep.set_generation(2);prep.mutable_owned_remote_prepare()->set_object_format(format.toStdString());prep.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(c.send(prep));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);enrollment=last.owned_remote_plan();workspace=QString::fromStdString(enrollment.workspace_id());QVERIFY(QRegularExpression("^[A-Za-z0-9]{16}$").match(workspace).hasMatch());QVERIFY(enrollment.independent_receiver_verified()&&enrollment.pack_bytes()>0);Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *q=confirm.mutable_owned_remote_confirm();q->set_workspace_id(enrollment.workspace_id());q->set_plan_id(enrollment.plan_id());q->set_receipt_digest(enrollment.receipt_digest());q->set_challenge(enrollment.challenge());q->set_explicitly_confirmed(true);QVERIFY(c.send(confirm));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);c.closeSession();}
        const auto generated=QDir("/tmp").filePath("gitdock-owned-remote-"+workspace),receiver=QDir(generated).filePath("receiver.git"),common=QString::fromStdString(enrollment.candidate_oid());root_+=QStringLiteral("-flow04");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto source=root_;
        auto native=[&](const QString &dir,const QStringList &args,QByteArray *out=nullptr,const QByteArray &input=QByteArray{}){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","file");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(dir);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture actor","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForStarted(10000))return false;if(!input.isEmpty()&&p.write(input)!=input.size())return false;p.closeWriteChannel();if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit||p.exitCode()!=0)return false;if(out)*out=p.readAllStandardOutput();return true;};
        auto seal=[](const QString &base){QMap<QString,QByteArray> out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),f.readAll());}return out;};
        auto post=[](QAbstractButton *b){if(b)QMetaObject::invokeMethod(b,"click",Qt::QueuedConnection);};
        auto receiverTip=[&]{QFile f(QDir(receiver).filePath("refs/heads/main"));return f.open(QIODevice::ReadOnly)?QString::fromLatin1(f.readAll().trimmed()):QString{};};
        auto advance=[&](const QString &old,const QString &message,QString &next){QByteArray tree,commit;if(!native(receiver,{"rev-parse",old+"^{tree}"},&tree)||!native(receiver,{"commit-tree",QString::fromLatin1(tree.trimmed()),"-p",old,"-m",message},&commit))return false;next=QString::fromLatin1(commit.trimmed());return next.size()==old.size()&&next!=old&&native(receiver,{"update-ref","refs/heads/main",next,old})&&receiverTip()==next;};
        // Fixture actor provisions only the existing common closure before
        // the receiver advances; reviewed/new receiver objects are missing
        // in the ordinary source until the actual product import transaction.
        QVERIFY(native(source,{"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(native(source,{"config","core.logAllRefUpdates","false"}));QByteArray pack;QVERIFY(native(receiver,{"pack-objects","--stdout","--revs"},&pack,common.toLatin1()+"\n"));QVERIFY(pack.startsWith("PACK"));QVERIFY(native(source,{"index-pack","--stdin","--strict"},nullptr,pack));QVERIFY(native(source,{"update-ref","refs/heads/main",common}));QVERIFY(native(source,{"update-ref","refs/remotes/origin/main",common}));QVERIFY(native(source,{"reset","--hard",common}));QVERIFY(write("local-only.txt","local-only commit\n"));QVERIFY(native(source,{"add","local-only.txt"}));QVERIFY(native(source,{"commit","-qm","local change"}));const auto local=QString::fromLatin1(read(".git/refs/heads/main").trimmed());QVERIFY(local.size()==common.size()&&local!=common);QVERIFY(native(source,{"remote","add","origin","file://"+receiver}));QVERIFY(native(source,{"config","branch.main.remote","origin"}));QVERIFY(native(source,{"config","branch.main.merge","refs/heads/main"}));QString reviewed,updated;QVERIFY(advance(common,"reviewed remote change",reviewed));QVERIFY(!native(source,{"cat-file","-e",reviewed+"^{commit}"}));const auto before=seal(source),receiverBefore=seal(receiver);QVERIFY(!before.isEmpty()&&!receiverBefore.isEmpty());
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=source;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(w.repo_.head_oid(),local.toStdString());
        QList<ControlledImportPublication> plans;ControlledImportPublication completed;QList<LiveRemoteObservation> observations;QList<LiveFetchObservation> fetches;RemoteReview comparison;bool expectStale=false,staleSeen=false;Failure stale;
        connect(&w.core_,&CoreClient::response,&w,[&](const Response&r){if(r.has_controlled_import_publication()){const auto &p=r.controlled_import_publication();if(p.plan_ready())plans.append(p);else completed=p;}if(r.has_live_remote_observation())observations.append(r.live_remote_observation());if(r.has_live_fetch_observation())fetches.append(r.live_fetch_observation());if(r.has_remote_review())comparison=r.remote_review();if(r.has_failure()&&expectStale){stale=r.failure();staleSeen=true;}});
        QMap<QString,QByteArray> receiverUpdated;auto importUi=[&](bool first){int phase=0;bool ok=true;const auto selected=first?reviewed:updated;QElapsedTimer elapsed;elapsed.start();QTimer timer;timer.setInterval(15);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>180000){ok=false;d->reject();return;}
                if(phase==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){auto *table=d->findChild<QTableWidget*>();if(!table||table->rowCount()!=1){ok=false;d->reject();return;}table->selectRow(0);for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){phase=1;post(b);return;}}
                if(phase==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){auto *status=d->findChild<QLabel*>("pushReviewSnapshot");auto *target=d->findChild<QLabel*>("pushReviewObservedTarget");auto *go=d->findChild<QPushButton*>("liveRemotePrepare");auto *send=d->findChild<QPushButton*>("pushReviewExecuteBlocked");if(status&&target&&go&&send){ok &= status->text().contains(QStringLiteral("领先 1 / 落后 0"))&&target->text().contains(common)&&!send->isEnabled()&&go->isEnabled();phase=2;post(go);return;}}
                if(phase==2){auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *go=d->findChild<QPushButton*>("liveRemoteRead");if(consent&&go){ok &= !consent->isChecked()&&!go->isEnabled();consent->setChecked(true);ok &= go->isEnabled();phase=3;post(go);return;}}
                if(phase==3){auto *status=d->findChild<QLabel*>("liveRemoteStatus");auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *go=d->findChild<QPushButton*>("liveFetchPreview");if(status&&consent&&go){ok &= status->text().contains(selected)&&status->text().contains(QStringLiteral("与之前核对的尖端不同"))&&consent->isEnabled()&&!go->isEnabled()&&!consent->isChecked()&&seal(source)==before&&receiverTip()==selected;if(ok&&!first)ok &= captureCommonFixture(d,"GD-230-actual-new-receiver-tip");consent->setChecked(true);ok &= go->isEnabled();phase=4;post(go);return;}}
                if(phase==4){auto *status=d->findChild<QLabel*>("liveFetchStatus");auto *consent=d->findChild<QCheckBox*>("controlledImportVaultConsent");auto *go=d->findChild<QPushButton*>("controlledImportPrepare");if(status&&consent&&go){ok &= status->text().contains(local)&&status->text().contains(selected)&&status->text().contains(QStringLiteral("实际 Git pack"))&&status->text().contains(QStringLiteral("未抓取、未写对象/引用/工作区"))&&consent->isEnabled()&&!go->isEnabled()&&seal(source)==before;if(ok&&!first)ok &= captureCommonFixture(d,"GD-230-actual-renewed-private-tree-comparison");consent->setChecked(true);ok &= go->isEnabled();phase=5;post(go);return;}}
                if(phase==5){auto *status=d->findChild<QLabel*>("controlledImportStatus");auto *consent=d->findChild<QCheckBox*>("controlledImportConsent");auto *go=d->findChild<QPushButton*>("controlledImportConfirm");if(status&&consent&&go){ok &= status->text().contains(local)&&status->text().contains(common)&&status->text().contains(selected)&&status->text().contains(".pack")&&status->text().contains(".idx")&&!consent->isChecked()&&!go->isEnabled()&&seal(source)==before;
                    if(first){ok &= seal(receiver)==receiverBefore&&advance(reviewed,"external fixture advance",updated);receiverUpdated=seal(receiver);ok &= updated!=reviewed&&!receiverUpdated.isEmpty()&&receiverUpdated!=receiverBefore&&seal(source)==before;expectStale=true;}
                    else ok &= seal(receiver)==receiverUpdated;
                    consent->setChecked(true);ok &= go->isEnabled();phase=6;post(go);return;}}
                if(phase==6&&!first){auto *status=d->findChild<QLabel*>("controlledImportStatus");if(status&&status->text().contains(QStringLiteral("实际两对象文件、源对象闭包及 tracking 已核验"))){ok &= status->text().contains(updated)&&read(".git/refs/remotes/origin/main").trimmed()==updated.toLatin1()&&seal(receiver)==receiverUpdated;phase=7;d->reject();return;}}
            });timer.start();w.pushReview_->click();if(first)QTRY_VERIFY_WITH_TIMEOUT(phase==6&&!w.active_&&staleSeen,180000);else QTRY_VERIFY_WITH_TIMEOUT(phase==7&&!w.active_,180000);timer.stop();QVERIFY(ok);};
        importUi(true);QVERIFY(staleSeen&&stale.code()==STALE_CONTEXT);expectStale=false;QCOMPARE(plans.size(),1);QVERIFY(plans[0].exact_backup_and_material()&&plans[0].fast_forward_verified()&&plans[0].candidate_oid()==reviewed.toStdString()&&plans[0].expected_old_oid()==common.toStdString());QCOMPARE(seal(source),before);QCOMPARE(seal(receiver),receiverUpdated);QVERIFY(!native(source,{"cat-file","-e",updated+"^{commit}"}));
        importUi(false);QCOMPARE(plans.size(),2);QVERIFY(plans[1].plan_id()!=plans[0].plan_id()&&plans[1].challenge()!=plans[0].challenge()&&plans[1].expected_old_oid()==common.toStdString()&&plans[1].candidate_oid()==updated.toStdString()&&plans[1].fast_forward_verified());QCOMPARE(observations.size(),2);QVERIFY(observations[1].snapshot_changed()&&!observations[1].network_used()&&observations[1].observed_main_oid()==updated.toStdString());QCOMPARE(fetches.size(),2);QVERIFY(fetches[1].private_receiver_verified()&&!fetches[1].network_used()&&fetches[1].remote_oid()==updated.toStdString());QVERIFY(completed.completed()&&!completed.unknown()&&completed.source_object_closure_verified()&&completed.source_config_head_verified()&&completed.receiver_unchanged()&&completed.observed_tracking_oid()==updated.toStdString());
        auto actual=seal(source),old=before;const auto packPath=".git/objects/pack/"+QString::fromStdString(plans[1].pack_filename()),indexPath=".git/objects/pack/"+QString::fromStdString(plans[1].index_filename());QVERIFY(!old.contains(packPath)&&!old.contains(indexPath)&&!actual.take(packPath).isEmpty()&&!actual.take(indexPath).isEmpty());QCOMPARE(actual.take(".git/refs/remotes/origin/main").trimmed(),updated.toLatin1());QCOMPARE(old.take(".git/refs/remotes/origin/main").trimmed(),common.toLatin1());QCOMPARE(actual,old);QCOMPARE(seal(receiver),receiverUpdated);QVERIFY(native(source,{"cat-file","-e",updated+"^{commit}"}));
        // Real renewed local comparison. No invented local branch pointing
        // at a remote-only object to make the local-only strategy gate pass.
        w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);const auto finalBefore=seal(source);for(bool pull:{true,false}){int phase=0;bool ok=true;QElapsedTimer elapsed;elapsed.start();QTimer timer;timer.setInterval(15);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>90000){ok=false;d->reject();return;}
                if(phase==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){auto *table=d->findChild<QTableWidget*>();if(!table||table->rowCount()!=1){ok=false;d->reject();return;}table->selectRow(0);for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){phase=1;post(b);return;}}
                if(phase==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){auto *tabs=d->findChild<QTabWidget*>("remoteReviewTabs");auto *graph=d->findChild<QLabel*>("remoteReviewGraph");auto *summary=d->findChild<QLabel*>("pushReviewSnapshot");auto *target=d->findChild<QLabel*>("pushReviewObservedTarget");auto *send=d->findChild<QPushButton*>("pushReviewExecuteBlocked");if(tabs&&graph&&summary&&target&&send){QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();ok &= tabs->currentIndex()==(pull?2:3)&&graph->text().contains(QStringLiteral("本地领先 1 · 本地落后 2"))&&graph->text().contains(common)&&graph->text().contains(local)&&graph->text().contains(updated)&&summary->text().contains(QStringLiteral("领先 1 / 落后 2"))&&target->text().contains(updated)&&labels.contains(QStringLiteral("仅快进不可行"))&&!send->isEnabled()&&seal(source)==finalBefore&&seal(receiver)==receiverUpdated;if(ok)ok &= captureCommonFixture(d,pull?"GD-049-actual-diverged-integration-readiness":"GD-003-actual-renewed-diverged-push-risk");phase=2;d->reject();return;}}
            });timer.start();(pull?w.pullReview_:w.pushReview_)->click();QTRY_VERIFY_WITH_TIMEOUT(phase==2&&!w.active_,90000);timer.stop();QVERIFY(ok);QVERIFY(comparison.graph_known()&&comparison.ahead()==1&&comparison.behind()==2&&comparison.merge_base_oid()==common.toStdString()&&comparison.observed_upstream_oid()==updated.toStdString());}
        // Actual bounded revision-range controls show precisely each side's
        // commits. These are GD115, not a falsely labelled two-local-branch
        // GD067 view. No remote-only integration strategy is executed.
        auto *range=w.findChild<QPushButton*>("revisionRangeButton");QVERIFY(range);for(bool left:{true,false}){int phase=0;bool ok=true;QTimer timer;timer.setInterval(15);QElapsedTimer elapsed;elapsed.start();connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>60000){ok=false;d->reject();return;}
                if(phase==0){auto *start=d->findChild<QLineEdit*>("revisionRangeStart");auto *end=d->findChild<QLineEdit*>("revisionRangeEnd");if(start&&end){start->setText(left?updated:local);end->setText(left?local:updated);for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("在提交图中查看")){phase=1;post(b);return;}}}
                if(phase==1){auto *rows=d->findChild<QTableWidget*>("revisionRangeRows");auto *status=d->findChild<QLabel*>("revisionRangeStatus");if(rows&&status){const QStringList expected=left?QStringList{local}:QStringList{updated,reviewed};QStringList actual;for(int i=0;i<rows->rowCount();++i)actual<<rows->item(i,0)->text();ok &= actual==expected&&status->text().contains(QStringLiteral("拓扑结果"))&&seal(source)==finalBefore&&seal(receiver)==receiverUpdated;if(ok)ok &= captureCommonFixture(d,left?"GD-115-actual-local-exclusive-range":"GD-115-actual-remote-exclusive-range");phase=2;d->reject();return;}}
            });timer.start();range->click();QTRY_VERIFY_WITH_TIMEOUT(phase==2&&!w.active_,60000);timer.stop();QVERIFY(ok);}
        QCOMPARE(seal(source),finalBefore);QCOMPARE(seal(receiver),receiverUpdated);QCOMPARE(read(".git/refs/heads/main").trimmed(),local.toLatin1());QCOMPARE(read(".git/refs/remotes/origin/main").trimmed(),updated.toLatin1());
#endif
    }

    void ordinaryMissingObjectsUsesApprovedPackIndexAndIndependentConfirm(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format("sha1");prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();
        Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *command=confirm.mutable_owned_remote_confirm();command->set_plan_id(plan.plan_id());command->set_receipt_digest(plan.receipt_digest());command->set_workspace_id(plan.workspace_id());command->set_challenge(plan.challenge());command->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);
        producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        const QString ordinary=root_;
        const QString receiver="/tmp/gitdock-owned-remote-"+workspace+"/receiver.git";
        QVERIFY(git({"config","core.logAllRefUpdates","false"}));
        QVERIFY(git({"remote","add","origin","file://"+receiver}));
        auto sourceRead=[&](const QString &name){QFile f(QDir(ordinary).filePath(name));if(!f.open(QIODevice::ReadOnly))return QByteArray();return f.readAll();};
        const auto before=sourceRead(".git/config"),index=sourceRead(".git/index"),head=sourceRead(".git/HEAD"),work=sourceRead("focus.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=ordinary;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool consentGated=false,packGated=false,publishGated=false,observed=false;QString packFile,indexFile;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *button=d->findChild<QPushButton*>("liveFetchPreview");if(!consent||!button){d->reject();return;}
                packGated=!button->isEnabled()&&consent->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=4;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==4&&d->windowTitle()==QStringLiteral("实际私有抓取预核验")){
                auto *vault=d->findChild<QCheckBox*>("controlledImportVaultConsent");auto *button=d->findChild<QPushButton*>("controlledImportPrepare");if(!vault||!button||!vault->isEnabled()||button->isEnabled()){d->reject();return;}
                vault->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=5;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==5&&d->windowTitle()==QStringLiteral("受控缺失对象导入 · 独立确认")){
                auto *consent=d->findChild<QCheckBox*>("controlledImportConsent");auto *button=d->findChild<QPushButton*>("controlledImportConfirm");if(!consent||!button){d->reject();return;}
                auto *status=d->findChild<QLabel*>("controlledImportStatus");QDir vault("/tmp/gitdock-owned-remote-"+workspace);
                publishGated=!button->isEnabled()&&status&&status->text().contains(".pack")&&status->text().contains(".idx")&&!QFileInfo::exists(QDir(ordinary).filePath(".git/refs/remotes/origin/main"))&&!vault.entryList({"controlled-import-*.enrollment"},QDir::Files).isEmpty();
                consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=6;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==6&&d->windowTitle()==QStringLiteral("受控对象导入核验")){
                auto *status=d->findChild<QLabel*>("controlledImportStatus");observed=status&&status->text().contains("实际两对象文件、源对象闭包及 tracking 已核验");step=7;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==7&&!window.active_,150000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&packGated&&publishGated&&observed);QCOMPARE(sourceRead(".git/config"),before);QCOMPARE(sourceRead(".git/index"),index);QCOMPARE(sourceRead(".git/HEAD"),head);QCOMPARE(sourceRead("focus.txt"),work);QCOMPARE(sourceRead(".git/refs/remotes/origin/main").trimmed(),QByteArray::fromStdString(plan.candidate_oid()));
    }

    void ordinaryUpstreamActualSyncAndLocalSelectedEdit(){
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned local receiver capability");
        OwnedRemotePlan plan;{
            CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
            Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
            Request prep;prep.set_request_id(2);prep.set_generation(2);prep.mutable_owned_remote_prepare()->set_object_format("sha1");prep.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prep));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);plan=last.owned_remote_plan();
            Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *n=confirm.mutable_owned_remote_confirm();n->set_plan_id(plan.plan_id());n->set_receipt_digest(plan.receipt_digest());n->set_workspace_id(plan.workspace_id());n->set_challenge(plan.challenge());n->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id()),candidate=QString::fromStdString(plan.candidate_oid());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct Cleanup{QString id;~Cleanup(){QDir dir("/tmp/gitdock-owned-remote-"+id);if(dir.exists("enrollment")&&!QFileInfo(dir.path()).isSymLink())dir.removeRecursively();}}cleanup{workspace};
        const QString receiver="/tmp/gitdock-owned-remote-"+workspace+"/receiver.git";
        QTemporaryDir ordinary(temp_.filePath("ordinary-upstream-XXXXXX"));QVERIFY(ordinary.isValid());
        struct RestoreRoot{QString &target;QString saved;~RestoreRoot(){target=saved;}}restore{root_,root_};root_=ordinary.path();
        QVERIFY(git({"init","-q","-b","main"}));QVERIFY(git({"config","core.autocrlf","false"}));
        QVERIFY(git({"-c","protocol.file.allow=always","fetch","--no-tags","--no-write-fetch-head",receiver,candidate}));QVERIFY(git({"update-ref","refs/heads/main",candidate}));QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"remote","add","origin","file://"+receiver}));QVERIFY(git({"update-ref","refs/remotes/origin/main",candidate}));QVERIFY(git({"config","branch.main.remote","origin"}));QVERIFY(git({"config","branch.main.merge","refs/heads/main"}));
        QVERIFY(write("draft.txt","unstaged fixture edit\n"));const auto config=read(".git/config"),index=read(".git/index"),head=read(".git/HEAD"),work=read("draft.txt"),tracking=read(".git/refs/remotes/origin/main");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int stage=0;bool gated=false,observed=false,failed=false,timedOut=false;QTimer timer;timer.setInterval(25);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){QTimer::singleShot(0,d,&QDialog::reject);return;}
            if(d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                if(stage==1)return;auto *t=d->findChild<QTableWidget*>();QPushButton *b=nullptr;for(auto *candidate:d->findChildren<QPushButton*>())if(candidate->text()==QStringLiteral("核对选中远端"))b=candidate;
                if(stage!=0||!t||t->rowCount()!=1||!b){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}t->selectRow(0);if(!b->isEnabled()){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                stage=1;QTimer::singleShot(0,b,&QPushButton::click);return;
            }
            if(d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(stage==2)return;auto *b=d->findChild<QPushButton*>("ordinaryUpstreamPrepare");if(stage!=1||!b||!b->isEnabled()){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                stage=2;QTimer::singleShot(0,b,&QPushButton::click);return;
            }
            if(auto *b=d->findChild<QPushButton*>("ordinaryUpstreamRead")){
                if(stage==3)return;auto *consent=d->findChild<QCheckBox*>("ordinaryUpstreamConsent"),*edit=d->findChild<QCheckBox*>("ordinaryUpstreamEditConsent");auto *files=d->findChild<QTableWidget*>("ordinaryUpstreamEditCandidates");
                if(stage!=2||!consent||!edit||!files||!consent->isEnabled()){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                int row=-1;for(int i=0;i<files->rowCount();++i)if(files->item(i,0)&&files->item(i,0)->text()=="draft.txt")row=i;
                gated=!b->isEnabled()&&row>=0;if(row<0){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}files->selectRow(row);consent->setChecked(true);gated&=!b->isEnabled();edit->setChecked(true);
                if(!b->isEnabled()){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}stage=3;QTimer::singleShot(0,b,&QPushButton::click);return;
            }
            if(auto *status=d->findChild<QLabel*>("ordinaryUpstreamStatus")){
                if(stage==4)return;auto *e=d->findChild<QTableWidget*>("ordinaryUpstreamEditEvidence");QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                observed=stage==3&&status->text().contains(QStringLiteral("提交关系已同步"))&&labels.contains(QStringLiteral("领先 0 / 落后 0"))&&e&&e->rowCount()==1&&e->item(0,0)&&e->item(0,1)&&e->item(0,0)->text()=="draft.txt"&&e->item(0,1)->text().contains(QStringLiteral("本地编辑"));
                stage=4;QTimer::singleShot(0,d,&QDialog::reject);return;
            }
            failed=true;QTimer::singleShot(0,d,&QDialog::reject);
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{timedOut=true;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))QTimer::singleShot(0,d,&QDialog::reject);});
        watchdog.start(90000);timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT((stage==4||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),90000);timer.stop();watchdog.stop();
        QVERIFY(gated&&observed&&!failed&&!timedOut);QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("draft.txt"),work);QCOMPARE(read(".git/refs/remotes/origin/main"),tracking);
    }

    void ordinarySelectedExistingTrackingRequiresExactFastForwardBackup_data(){QTest::addColumn<bool>("differentHead");QTest::newRow("candidate-is-head")<<false;QTest::newRow("candidate-already-present-different-head")<<true;}
    void ordinarySelectedExistingTrackingRequiresExactFastForwardBackup(){
        QFETCH(bool,differentHead);
        using namespace gitdock::v1;
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for owned fixture");
        OwnedRemotePlan plan;{
        CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
        producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);
        Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
        Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format("sha1");prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prepare));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);
        plan=last.owned_remote_plan();
        Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *command=confirm.mutable_owned_remote_confirm();command->set_plan_id(plan.plan_id());command->set_receipt_digest(plan.receipt_digest());command->set_workspace_id(plan.workspace_id());command->set_challenge(plan.challenge());command->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));
        QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);
        producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());
        QVERIFY(workspace.size()==16&&plan.workspace_id().find_first_not_of("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")==std::string::npos);
        struct FixtureCleanup{QString id;~FixtureCleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        QTemporaryDir ordinaryDir(temp_.filePath("ordinary-selected-XXXXXX"));QVERIFY(ordinaryDir.isValid());const QString ordinary=ordinaryDir.path();
        struct RestoreRoot{QString &target;QString saved;~RestoreRoot(){target=saved;}} restoreRoot{root_,root_};root_=ordinary;
        QVERIFY(git({"init","-q","-b","main"}));
        const QString receiver="/tmp/gitdock-owned-remote-"+workspace+"/receiver.git";const QString old=QString::fromStdString(plan.candidate_oid());
        auto remoteOut=[&](const QStringList &args)->QByteArray{
            QProcess p;QProcessEnvironment env;env.insert("HOME",temp_.path());env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));p.setProcessEnvironment(env);p.setWorkingDirectory(receiver);
            p.start(git_,QStringList{"-c","user.name=Generated advance","-c","user.email=advance@example.invalid","-c","maintenance.auto=false","-c","gc.auto=0"}+args);
            if(!p.waitForFinished(15000)||p.exitCode()!=0)return {};return p.readAllStandardOutput().trimmed();
        };
        const QString tree=QString::fromLatin1(remoteOut({"rev-parse",old+"^{tree}"}));QVERIFY(tree.size()==40);
        const QString advanced=QString::fromLatin1(remoteOut({"commit-tree",tree,"-p",old,"-m","advance"}));QVERIFY(advanced.size()==40);
        root_=receiver;QVERIFY(git({"update-ref","refs/heads/main",advanced,old}));root_=ordinary;
        QVERIFY(git({"-c","protocol.file.allow=always","fetch","--no-tags","--no-write-fetch-head",receiver,advanced}));
        QVERIFY(git({"update-ref","refs/heads/main",differentHead?old:advanced}));QVERIFY(git({"config","core.logAllRefUpdates","false"}));
        QVERIFY(git({"update-ref","refs/remotes/origin/main",old}));
        QVERIFY(git({"remote","add","origin","file://"+receiver}));
        auto sourceRead=[&](const QString &name){QFile f(QDir(ordinary).filePath(name));if(!f.open(QIODevice::ReadOnly))return QByteArray();return f.readAll();};
        const auto before=sourceRead(".git/config"),index=sourceRead(".git/index"),head=sourceRead(".git/HEAD"),headTip=sourceRead(".git/refs/heads/main"),work=sourceRead("draft.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=ordinary;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool consentGated=false,packGated=false,publishGated=false,observed=false;QTimer timer;timer.setInterval(30);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();if(!t||t->rowCount()!=1){d->reject();return;}t->selectRow(0);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对选中远端")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                if(auto *b=d->findChild<QPushButton*>("liveRemotePrepare")){step=2;QTimer::singleShot(0,b,&QPushButton::click);}
            }else if(step==2&&d->windowTitle()==QStringLiteral("实时读取 · 明确确认")){
                auto *consent=d->findChild<QCheckBox*>("liveRemoteConsent");auto *button=d->findChild<QPushButton*>("liveRemoteRead");if(!consent||!button){d->reject();return;}
                consentGated=!button->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=3;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==3&&d->windowTitle()==QStringLiteral("已观察接收器实时引用")){
                auto *consent=d->findChild<QCheckBox*>("liveFetchConsent");auto *button=d->findChild<QPushButton*>("liveFetchPreview");if(!consent||!button){d->reject();return;}
                packGated=!button->isEnabled()&&consent->isEnabled();consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=4;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==4&&d->windowTitle()==QStringLiteral("实际私有抓取预核验")){
                auto *vault=d->findChild<QCheckBox*>("ordinaryVaultConsent");auto *button=d->findChild<QPushButton*>("ordinaryTrackingPrepare");if(!vault||!button||!vault->isEnabled()||button->isEnabled()){d->reject();return;}
                vault->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=5;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==5&&d->windowTitle()==QStringLiteral("普通仓库固定跟踪 · 独立确认")){
                auto *consent=d->findChild<QCheckBox*>("ordinaryTrackingConsent");auto *button=d->findChild<QPushButton*>("ordinaryTrackingConfirm");if(!consent||!button){d->reject();return;}
                QDir vault("/tmp/gitdock-owned-remote-"+workspace);
                auto *status=d->findChild<QLabel*>("ordinaryTrackingStatus");
                publishGated=!button->isEnabled()&&sourceRead(".git/refs/remotes/origin/main").trimmed()==old.toLatin1()&&!vault.entryList({"ordinary-tracking-*.enrollment"},QDir::Files).isEmpty()&&status&&status->text().contains("明确快进祖先")&&status->text().contains(old)&&(!differentHead||status->text().contains("候选对象已在源中"));
                consent->setChecked(true);if(!button->isEnabled()){d->reject();return;}step=6;QTimer::singleShot(0,button,&QPushButton::click);
            }else if(step==6&&d->windowTitle()==QStringLiteral("普通仓库固定跟踪核验")){
                auto *status=d->findChild<QLabel*>("ordinaryTrackingStatus");observed=status&&status->text().contains("已实际核验固定 tracking");step=7;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(240000);
        timer.start();window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(step==7&&!window.active_,240000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&packGated&&publishGated&&observed);QCOMPARE(sourceRead(".git/config"),before);QCOMPARE(sourceRead(".git/index"),index);QCOMPARE(sourceRead(".git/HEAD"),head);QCOMPARE(sourceRead(".git/refs/heads/main"),headTip);QCOMPARE(sourceRead("draft.txt"),work);QCOMPARE(sourceRead(".git/refs/remotes/origin/main").trimmed(),advanced.toLatin1());
    }

    void pinnedFlow03AuthAndLocalAlternative_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow03AuthAndLocalAlternative(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict native fixture requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);root_+=QStringLiteral("-flow03");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const auto source=root_;QTemporaryDir receiverParent;QVERIFY(receiverParent.isValid());const auto receiver=receiverParent.filePath("receiver");
        auto fixed=[&](const QString &dir,const QStringList &args,QByteArray *output=nullptr){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","file");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("LC_ALL","C");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(dir);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit)return false;if(output)*output=p.readAllStandardOutput()+p.readAllStandardError();return p.exitCode()==0;};
        auto seal=[](const QString &base){QMap<QString,QByteArray> out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),f.readAll());}return out;};
        auto post=[](QAbstractButton *b){if(b)QMetaObject::invokeMethod(b,"click",Qt::QueuedConnection);};
        QVERIFY(fixed(source,{"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(write("file.txt","base\n"));QVERIFY(fixed(source,{"add","file.txt"}));QVERIFY(fixed(source,{"-c","core.logAllRefUpdates=false","commit","-qm","remote base"}));const auto base=QString::fromLatin1(read(".git/refs/heads/main").trimmed());
        QVERIFY(fixed(receiverParent.path(),{"clone","-q","--template=","--no-hardlinks","--single-branch","-b","main",source,receiver}));QVERIFY(fixed(receiver,{"config","receive.denyCurrentBranch","refuse"}));QVERIFY(write("file.txt","new local tip\n"));QVERIFY(fixed(source,{"add","file.txt"}));QVERIFY(fixed(source,{"-c","core.logAllRefUpdates=false","commit","-qm","local retained commit"}));const auto tip=QString::fromLatin1(read(".git/refs/heads/main").trimmed());QVERIFY(tip.size()==(format=="sha1"?40:64)&&tip!=base);const auto minimalConfig=read(".git/config");QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/logs")));
        auto remoteFixture=[&](const QString &branch){return fixed(source,{"config","remote.origin.url","https://fixture-user:fixture-password@flow03-invalid.example.invalid/repository"})&&fixed(source,{"config","remote.origin.fetch","+refs/heads/*:refs/remotes/origin/*"})&&fixed(source,{"config","branch."+branch+".remote","origin"})&&fixed(source,{"config","branch."+branch+".merge","refs/heads/main"})&&fixed(source,{"-c","core.logAllRefUpdates=false","update-ref","--no-deref","refs/remotes/origin/main",base});};
        QVERIFY(remoteFixture("main"));QVERIFY(fixed(source,{"config","credential.helper","!echo forbidden > fixture-auth-forbidden"}));const auto beforeAuth=seal(source),receiverBefore=seal(receiver);QVERIFY(!beforeAuth.isEmpty()&&!receiverBefore.isEmpty());
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=source;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(w.repo_.head_oid(),tip.toStdString());
        QList<SelectedAuthObservation> auth;QList<RemoteReview> directions;
        connect(&w.core_,&CoreClient::response,&w,[&](const Response &r){if(r.has_selected_auth_observation())auth.append(r.selected_auth_observation());if(r.has_remote_review())directions.append(r.remote_review());});
        auto directionUi=[&](const QString &branch,bool authorize,int pass){
            int phase=0;bool ok=true;QString problem;QPointer<QDialog> acted;QElapsedTimer elapsed;elapsed.start();QTimer timer,watchdog;timer.setInterval(15);watchdog.setSingleShot(true);
            const auto beforeDirection=directions.size(),beforeAuthCount=auth.size();const auto tree=w.repo_.tree_id();
            auto fail=[&](const QString &why){if(problem.isEmpty()){problem=why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<"FLOW03 direction"<<pass<<problem;}ok=false;unwindFixtureModals();};
            auto step=[&](int next,const char *name){qInfo().noquote()<<"FLOW03 direction"<<pass<<phase<<name;phase=next;};
            auto click=[&](QAbstractButton *button){if(!button||!button->isEnabled()||!postModal(button,"click"))fail("required actual button absent/disabled");};
            connect(&watchdog,&QTimer::timeout,&w,[&]{fail("independent direction modal watchdog");});
            connect(&timer,&QTimer::timeout,&w,[&]{
                if(problem.isEmpty()&&elapsed.elapsed()>90000)fail("direction modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}
                auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(labels.contains("fixture-password")||labels.contains("flow03-invalid.example.invalid")||labels.contains("fixture-auth-forbidden")){fail("unredacted fixture address/credential marker");return;}
                if(phase==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                    auto *table=d->findChild<QTableWidget*>();if(!table||table->rowCount()!=1||!table->item(0,0)||table->item(0,0)->text()!="origin"){fail("exact selected remote row absent");return;}table->selectRow(0);
                    for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("核对选中远端")){step(1,"actual selected remote review");click(button);return;}
                }
                if(phase==1&&d->windowTitle()==QStringLiteral("离线远端安全复核")){
                    auto *tabs=d->findChild<QTabWidget*>("remoteReviewTabs");auto *local=d->findChild<QLabel*>("pushReviewLocal");auto *target=d->findChild<QLabel*>("pushReviewObservedTarget");auto *summary=d->findChild<QLabel*>("pushReviewSnapshot");auto *send=d->findChild<QPushButton*>("pushReviewExecuteBlocked");auto *go=d->findChild<QPushButton*>("selectedAuthPrepare");
                    // MainWindow's earlier response slot synchronously opens
                    // this dialog. Our later observer receives the exact typed
                    // reply only after it closes. Verify rendered response
                    // semantics now; bind the actual fresh reply below.
                    if(!tabs||!local||!target||!summary||!send||!go||tabs->currentIndex()!=3||!local->text().contains("refs/heads/"+branch)||!local->text().contains(tip)||!target->text().contains(base)||!summary->text().contains(QStringLiteral("领先 1 / 落后 0"))||send->isEnabled()){fail("actual direction labels/blocked push mismatch");return;}
                    if(pass==0&&!captureCommonFixture(d,"GD-224-actual-main-direction-before-auth")){fail("actual direction capture");return;}
                    if(!authorize){if(!captureCommonFixture(d,"GD-003-actual-local-feature-direction")){fail("actual alternate branch direction capture");return;}step(4,"read-only feature direction");if(!postModal(d,"reject"))fail("cannot close actual direction");return;}
                    step(2,"explicit selected remote auth prepare");click(go);return;
                }
                if(phase==2){auto *consent=d->findChild<QCheckBox*>("selectedAuthConsent");auto *go=d->findChild<QPushButton*>("selectedAuthRun");if(consent&&go){
                    if(!consent->isEnabled()||consent->isChecked()||go->isEnabled()||!labels.contains(QStringLiteral("推送"))){fail("actual auth consent/direction mismatch");return;}consent->setChecked(true);step(3,"explicit one-shot loopback consent");click(go);return;}}
                if(phase==3){auto *status=d->findChild<QLabel*>("selectedAuthObserved");if(status){
                    if(!status->text().contains("HTTP 401")||!status->text().contains(QStringLiteral("单次请求"))||!status->text().contains(QStringLiteral("不是所选服务器"))){fail("actual one-shot refusal readback mismatch");return;}
                    if(pass==0&&!captureCommonFixture(d,"GD-225-actual-loopback-auth-refusal")){fail("actual refusal capture");return;}step(4,"actual readback and close");if(!postModal(d,"reject"))fail("cannot close actual refusal");return;}}
                fail("unexpected actual direction/auth modal");
            });
            timer.start();watchdog.start(95000);QVERIFY(postModal(w.pushReview_,"click"));
            QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==4&&!w.active_&&!QApplication::activeModalWidget()&&directions.size()==beforeDirection+1&&auth.size()==beforeAuthCount+(authorize?1:0)),qPrintable(fixtureModalState(w,phase)),105000);
            timer.stop();watchdog.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(ok);QVERIFY(!w.active_);
            QCOMPARE(directions.size(),beforeDirection+1);const auto &direction=directions.last();
            QVERIFY(direction.tree_id()==tree&&direction.remote_name()=="origin"&&direction.graph_known()&&direction.refs_known()&&direction.head_oid()==tip.toStdString()&&direction.observed_upstream_oid()==base.toStdString()&&direction.ahead()==1&&direction.behind()==0);
            QCOMPARE(auth.size(),beforeAuthCount+(authorize?1:0));if(authorize){const auto &observed=auth.last();QVERIFY(observed.tree_id()==tree&&observed.remote_name()=="origin"&&observed.local_head_oid()==tip.toStdString()&&observed.direction()==SELECTED_AUTH_DIRECTION_PUSH);}
        };
        directionUi("main",true,0);directionUi("main",true,1);QCOMPARE(auth.size(),2);QVERIFY(auth[0].receipt_id()!=auth[1].receipt_id());for(const auto &v:auth){QVERIFY(v.http_status()==401&&v.requests()==1&&v.exit_code()!=0&&v.loopback_only()&&v.production_auth_unknown()&&v.receipt_consumed()&&v.source_identity_config_head_verified()&&!v.credentials_sent()&&!v.automatic_retry()&&!v.remote_write_performed());QVERIFY(v.SerializeAsString().find("fixture-password")==std::string::npos);}
        QCOMPARE(seal(source),beforeAuth);QCOMPARE(seal(receiver),receiverBefore);QVERIFY(!QFileInfo::exists(QDir(source).filePath("fixture-auth-forbidden")));
        // Independent disposable fixture actor: actual non-force FF to the
        // exact local checked-out receiver is rejected by native policy. This
        // is NOT an actual external authentication or a product push route.
        QVERIFY(fixed(source,{"merge-base","--is-ancestor",base,tip}));QByteArray rejected;QVERIFY(!fixed(source,{"-c","credential.helper=","push","--porcelain","--no-verify","--",receiver,tip+":refs/heads/main"},&rejected));QVERIFY(rejected.contains("[remote rejected]")&&rejected.contains("branch is currently checked out"));QCOMPARE(seal(source),beforeAuth);auto protectedReceiver=seal(receiver);QCOMPARE(protectedReceiver.value(".git/refs/heads/main"),receiverBefore.value(".git/refs/heads/main"));QCOMPARE(protectedReceiver.value(".git/index"),receiverBefore.value(".git/index"));QCOMPARE(protectedReceiver.value("file.txt"),receiverBefore.value("file.txt"));QVERIFY(!protectedReceiver.contains(".git/refs/heads/feature-review"));
        // Same generated physical source, explicit independent fixture-only
        // restore of minimal config. The strict branch writer must still see
        // no configured remote/extra branch; no product configuration bypass.
        QVERIFY(fixed(source,{"-c","core.logAllRefUpdates=false","update-ref","--no-deref","-d","refs/remotes/origin/main",base}));QVERIFY(write(".git/config",minimalConfig));w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);const auto branchBefore=seal(source);QVERIFY(!branchBefore.isEmpty());
        // Actual typed source-bound GDA artifact generated by the normal core
        // for this fixture, then selected through real branch UI file picker.
        QTemporaryDir backupDir,vault;QVERIFY(backupDir.isValid()&&vault.isValid());QVERIFY(QFile::setPermissions(vault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto archive=backupDir.filePath("flow03.gda");DurableBackupExportResult proof;{
            CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
            Request open;open.set_request_id(2);open.set_generation(2);open.mutable_open()->set_directory(source.toStdString());open.mutable_open()->set_trusted(true);QVERIFY(producer.send(open));QTRY_VERIFY_WITH_TIMEOUT(last.has_repository(),30000);const auto repo=last.repository();QCOMPARE(repo.head_oid(),tip.toStdString());Request rehearsal;rehearsal.set_request_id(3);rehearsal.set_generation(3);auto *r=rehearsal.mutable_reset_rehearsal();r->set_tree_id(repo.tree_id());r->set_head_oid(repo.head_oid());r->set_target_oid(repo.head_oid());QVERIFY(producer.send(rehearsal));QTRY_VERIFY_WITH_TIMEOUT(last.has_reset_rehearsal(),120000);const auto lease=last.reset_rehearsal().lease();QVERIFY(!lease.empty());Request exp;exp.set_request_id(4);exp.set_generation(4);auto *q=exp.mutable_durable_backup_export();q->set_tree_id(repo.tree_id());q->set_head_oid(repo.head_oid());q->set_target_oid(repo.head_oid());q->set_expected_lease(lease);q->set_destination_path(archive.toStdString());q->set_explicitly_selected(true);QVERIFY(producer.send(exp));QTRY_VERIFY_WITH_TIMEOUT(last.has_durable_backup_export(),120000);proof=last.durable_backup_export();QVERIFY(proof.raw_index_verified()&&proof.logical_restore_verified()&&proof.source_match_at_readback());producer.closeSession();}
        QCOMPARE(seal(source),branchBefore);QVERIFY(QFileInfo(archive).isFile());QVERIFY(proof.manifest_digest().size()==64&&proof.archive_sha256().size()==64);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);QCOMPARE(w.detailOid_,tip);int phase=0;bool branchOk=true;QElapsedTimer elapsed;elapsed.start();FixtureFileChooser backupPicker,vaultPicker;QTimer branchTimer;branchTimer.setInterval(15);connect(&branchTimer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>120000){branchOk=false;d->reject();return;}
            if(phase==0)if(auto *input=qobject_cast<QInputDialog*>(d)){input->setTextValue("feature-review");phase=1;input->accept();return;}
            if(phase==1)if(auto *go=d->findChild<QPushButton*>("ordinaryBranchCreateOnly")){if(!go->isEnabled()){branchOk=false;d->reject();return;}phase=2;post(go);return;}
            if(phase==2)if(auto *go=d->findChild<QPushButton*>("ordinaryBranchPickBackup")){phase=3;post(go);return;}
            if(phase==3)if(auto *f=qobject_cast<QFileDialog*>(d)){if(!backupPicker.drive(f,archive,false,&w,[&]{phase=4;},[&]{branchOk=false;phase=99;})){branchOk=false;d->reject();}return;}
            if(phase==4)if(auto *go=d->findChild<QPushButton*>("ordinaryBranchPickVault")){phase=5;post(go);return;}
            if(phase==5)if(auto *f=qobject_cast<QFileDialog*>(d)){if(!vaultPicker.drive(f,vault.path(),true,&w,[&]{phase=6;},[&]{branchOk=false;phase=99;})){branchOk=false;d->reject();}return;}
            if(phase==6){auto *manifest=d->findChild<QLineEdit*>("ordinaryBranchManifestDigest");auto *sha=d->findChild<QLineEdit*>("ordinaryBranchArchiveDigest");auto *go=d->findChild<QPushButton*>("ordinaryBranchPrepare");auto *sw=d->findChild<QCheckBox*>("ordinaryBranchSwitchBlocked");auto *pub=d->findChild<QCheckBox*>("ordinaryBranchPublishBlocked");if(manifest&&sha&&go&&sw&&pub){branchOk &= !go->isEnabled()&&!sw->isEnabled()&&!pub->isEnabled()&&!sw->isChecked()&&!pub->isChecked()&&seal(source)==branchBefore;manifest->setText(QString::fromStdString(proof.manifest_digest()));sha->setText(QString::fromStdString(proof.archive_sha256()));branchOk &= go->isEnabled();if(branchOk)branchOk &= captureCommonFixture(d,"GD-036-actual-local-feature-proof-selected");phase=7;post(go);return;}}
            if(phase==7){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->windowTitle()==QStringLiteral("确认仅创建分支")){branchOk &= m->text().contains(tip)&&m->text().contains("feature-review")&&m->defaultButton()==m->button(QMessageBox::No)&&seal(source)==branchBefore;phase=8;post(m->button(QMessageBox::Yes));return;}}
            if(phase==8){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->windowTitle()==QStringLiteral("仅创建分支 · 实际回读")){auto after=seal(source);branchOk &= m->text().contains(tip)&&m->text().contains("refs/heads/feature-review")&&after.take(".git/refs/heads/feature-review").trimmed()==tip.toLatin1()&&after==branchBefore;auto *close=m->button(QMessageBox::Close);branchOk &= close&&close->isVisible()&&close->isEnabled();phase=9;if(close)post(close);else postModal(d,"reject");return;}}
        });branchTimer.start();QVERIFY(postModal(w.branchDraft_,"click"));QTRY_VERIFY_WITH_TIMEOUT(phase==9&&!w.active_&&!QApplication::activeModalWidget()&&w.hasRepo_,120000);branchTimer.stop();QVERIFY(branchOk);auto afterBranch=seal(source);QCOMPARE(afterBranch.take(".git/refs/heads/feature-review").trimmed(),tip.toLatin1());QCOMPARE(afterBranch,branchBefore);QCOMPARE(seal(receiver),protectedReceiver);
        // External fixture-only switch and synthetic metadata, never claim
        // product switched or published remotely. The next real GD003 local
        // direction must now bind the actual feature ref and original tip.
        QVERIFY(fixed(source,{"-c","core.logAllRefUpdates=false","switch","-q","feature-review"}));QVERIFY(remoteFixture("feature-review"));w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(w.repo_.head_ref(),std::string("refs/heads/feature-review"));const auto finalBefore=seal(source);directionUi("feature-review",false,2);QCOMPARE(seal(source),finalBefore);QCOMPARE(seal(receiver),protectedReceiver);QVERIFY(!protectedReceiver.contains(".git/refs/heads/feature-review"));QCOMPARE(read(".git/refs/heads/main").trimmed(),tip.toLatin1());QCOMPARE(read(".git/refs/heads/feature-review").trimmed(),tip.toLatin1());
#endif
    }

    void pinnedFlow03ActualGeneratedPolicyPreview_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow03ActualGeneratedPolicyPreview(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict generated local fixture requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);QString workspace;struct Cleanup{QString &id;~Cleanup(){if(!QRegularExpression("^[A-Za-z0-9]{16}$").match(id).hasMatch())return;QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&QFileInfo(d.path()).isDir()&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};OwnedRemotePlan plan;OwnedRemoteStatus sent;
        {CoreClient c;Response last;connect(&c,&CoreClient::response,&c,[&](const Response&r){last=r;});c.start();QTRY_VERIFY_WITH_TIMEOUT(c.ready(),15000);Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(c.send(hello));QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);Request prepare;prepare.set_request_id(2);prepare.set_generation(2);prepare.mutable_owned_remote_prepare()->set_object_format(format.toStdString());prepare.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(c.send(prepare));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);plan=last.owned_remote_plan();workspace=QString::fromStdString(plan.workspace_id());QVERIFY(QRegularExpression("^[A-Za-z0-9]{16}$").match(workspace).hasMatch());QVERIFY(plan.independent_receiver_verified()&&plan.pack_bytes()>0);Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *q=confirm.mutable_owned_remote_confirm();q->set_workspace_id(plan.workspace_id());q->set_plan_id(plan.plan_id());q->set_receipt_digest(plan.receipt_digest());q->set_challenge(plan.challenge());q->set_explicitly_confirmed(true);QVERIFY(c.send(confirm));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);sent=last.owned_remote_status();c.closeSession();}
        const auto root=QDir("/tmp").filePath("gitdock-owned-remote-"+workspace),source=QDir(root).filePath("source"),receiver=QDir(root).filePath("receiver.git"),candidate=QString::fromStdString(plan.candidate_oid());
        auto bytes=[](const QString &p){QFile f(p);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};auto seal=[](const QString &base){QMap<QString,QByteArray> out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),f.readAll());}return out;};
        auto native=[&](const QStringList &args){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","file");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(receiver);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Generated advance","-c","user.email=advance@example.invalid"}+args);if(!p.waitForFinished(20000)||p.exitCode()!=0)return QByteArray{};return p.readAllStandardOutput();};
        const auto sourceBefore=seal(source);QVERIFY(!sourceBefore.isEmpty());const auto tree=QString::fromLatin1(native({"rev-parse",candidate+"^{tree}"}).trimmed());QVERIFY(tree.size()==candidate.size());QStringList args{"commit-tree",tree,"-m","advance"};if(format=="sha1")args<<"-p"<<candidate;const auto advanced=QString::fromLatin1(native(args).trimmed());QVERIFY(advanced.size()==candidate.size()&&advanced!=candidate);native({"update-ref","refs/heads/main",advanced,candidate});QCOMPARE(bytes(QDir(receiver).filePath("refs/heads/main")).trimmed(),advanced.toLatin1());const auto receiverBefore=seal(receiver);const auto taskBefore=bytes(QDir(root).filePath("tasks.sqlite"));QVERIFY(!receiverBefore.isEmpty()&&!taskBefore.isEmpty());
        // Actual generated divergence + real isolated native policy proof,
        // distinct from the checked-out receiver refusal in the other fixture.
        MainWindow w;w.show();w.gitPath_=git_;auto *entry=w.findChild<QPushButton*>("ownedRemoteEntry");QVERIFY(entry);const auto planId=QString::fromLatin1(QByteArray::fromStdString(plan.plan_id()).toHex());OwnedProtectedReviewObservation observed;int phase=0;bool ok=true;QElapsedTimer elapsed;elapsed.start();QTimer timer;timer.setInterval(10);auto post=[](QAbstractButton *b){if(b)QMetaObject::invokeMethod(b,"click",Qt::QueuedConnection);};
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>150000){ok=false;d->reject();return;}
            if(phase==0){auto *ws=d->findChild<QLineEdit*>("ownedRemoteWorkspace");auto *id=d->findChild<QLineEdit*>("ownedRemotePlanId");auto *go=d->findChild<QPushButton*>("ownedRemoteResultQuery");auto *policy=d->findChild<QPushButton*>("ownedRemoteProtectedReview");auto *core=d->findChild<CoreClient*>();if(ws&&id&&go&&policy&&core){ok &= !go->isEnabled()&&!policy->isEnabled();connect(core,&CoreClient::response,&w,[&](const Response&r){if(r.has_owned_protected_review_observation())observed=r.owned_protected_review_observation();});ws->setText(workspace);id->setText(planId);ok &= go->isEnabled();phase=1;post(go);return;}}
            if(phase==1||phase==2||phase==4){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->button(QMessageBox::Yes)){ok &= m->defaultButton()==m->button(QMessageBox::No);++phase;post(m->button(QMessageBox::Yes));return;}}
            if(phase==3){auto *status=d->findChild<QLabel*>("ownedRemoteStatus");auto *policy=d->findChild<QPushButton*>("ownedRemoteProtectedReview");if(status&&policy&&status->text().contains(QStringLiteral("目标实际已变化"))){ok &= status->text().contains(candidate)&&status->text().contains(advanced)&&policy->isEnabled()&&seal(receiver)==receiverBefore&&seal(source)==sourceBefore;phase=4;post(policy);return;}}
            if(phase==5){auto *status=d->findChild<QLabel*>("ownedRemoteStatus");if(status&&status->text().contains("non-fast-forward")){ok &= status->text().contains(QStringLiteral("这不是目标服务器的保护规则证明"))&&status->text().contains("refs/heads/gitdock-review")&&status->text().contains(QStringLiteral("未创建、未切换、未发送"))&&seal(receiver)==receiverBefore&&seal(source)==sourceBefore&&bytes(QDir(root).filePath("tasks.sqlite"))==taskBefore&&observed.actual_non_fast_forward_verified()&&observed.generated_policy_rejected()&&observed.new_branch_absent_verified()&&!observed.external_policy_verified()&&!observed.remote_write_performed()&&!observed.network_used();if(ok)ok &= captureCommonFixture(d,"GD-229-actual-generated-policy-refusal-preview");phase=6;d->reject();return;}}
        });timer.start();entry->click();timer.stop();QCOMPARE(phase,6);QVERIFY(ok);QVERIFY(observed.actual_non_fast_forward_verified()&&observed.generated_policy_rejected()&&observed.new_branch_absent_verified()&&observed.enrolled_source_unchanged()&&observed.enrolled_receiver_unchanged()&&observed.task_unchanged()&&!observed.external_policy_verified()&&!observed.remote_write_performed()&&!observed.network_used());QCOMPARE(observed.expected_oid(),candidate.toStdString());QCOMPARE(observed.observed_remote_oid(),advanced.toStdString());QCOMPARE(observed.task_id(),sent.task_id());QCOMPARE(observed.sequence(),sent.sequence());QCOMPARE(observed.remote_only_commits(),1u);QCOMPARE(observed.candidate_only_commits(),format=="sha1"?0u:1u);QCOMPARE(seal(receiver),receiverBefore);QCOMPARE(seal(source),sourceBefore);QCOMPARE(bytes(QDir(root).filePath("tasks.sqlite")),taskBefore);
#endif
    }

    void selectedRemoteAuthActualLoopbackRedactedOneShot(){
#ifndef Q_OS_LINUX
        QSKIP("selected native HTTP fixture Linux only");
#endif
        QVERIFY(git({"config","remote.origin.url","https://fetch-user:fixture-fetch-secret@fetch.invalid/private"}));
        QVERIFY(git({"config","remote.origin.pushurl","http://push-user:fixture-push-secret@push.invalid/private?token=fixture-query-secret"}));
        QVERIFY(git({"config","credential.helper","!echo forbidden > selected-helper-forbidden"}));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/config"),head=read(".git/HEAD"),index=read(".git/index");
        gitdock::v1::SelectedAuthObservation actualObservation;connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(r.has_selected_auth_observation())actualObservation=r.selected_auth_observation();});
        int stage=0;bool consentGated=false,masked=true,actual=false,captured=false;QTimer timer;timer.setInterval(25);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
            masked&=!labels.contains("fixture-fetch-secret")&&!labels.contains("fixture-push-secret")&&!labels.contains("fixture-query-secret")&&!labels.contains("push.invalid")&&!labels.contains("fetch.invalid")&&!labels.contains("selected-helper-forbidden");
            if(stage==0&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *t=d->findChild<QTableWidget*>();auto *b=d->findChild<QPushButton*>("selectedRemoteAuth");if(!t||!b||t->rowCount()!=1){d->reject();return;}
                t->selectRow(0);if(!b->isEnabled()){d->reject();return;}stage=1;QTimer::singleShot(0,b,&QPushButton::click);
            }else if(stage==1&&d->windowTitle()==QStringLiteral("选中远端认证复核 · 外部状态未知")){
                auto *box=d->findChild<QCheckBox*>("selectedAuthConsent");auto *b=d->findChild<QPushButton*>("selectedAuthRun");if(!box||!b||!box->isEnabled()){d->reject();return;}
                consentGated=!b->isEnabled()&&labels.contains("推送")&&labels.contains("http");box->setChecked(true);if(!b->isEnabled()){d->reject();return;}stage=2;QTimer::singleShot(0,b,&QPushButton::click);
            }else if(stage==2&&d->windowTitle()==QStringLiteral("本机真实认证拒绝观察 · 原远端未知")){
                auto *status=d->findChild<QLabel*>("selectedAuthObserved");actual=status&&status->text().contains("HTTP 401")&&status->text().contains("单次请求")&&status->text().contains("不是所选服务器");if(actual)captured=captureCommonFixture(d,"GD-225-loopback-observation");stage=3;d->reject();
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(60000);
        timer.start();window.privateAuth_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!window.active_,60000);timer.stop();watchdog.stop();
        QVERIFY(consentGated&&masked&&actual&&captured);QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("selected-helper-forbidden")));
        QVERIFY(actualObservation.http_status()==401&&actualObservation.requests()==1&&actualObservation.exit_code()!=0);
        auto &audit=window.core_.taskAudit();const auto records=audit.records();QString taskId;int count=0;
        for(const auto &r:records)if(r.action==gitdock::v1::Request::kSelectedAuthRun&&r.tree==audit.currentTree()){++count;taskId=r.id;QCOMPARE(r.state,int(TaskAudit::Completed));}
        QCOMPARE(count,1);QVERIFY(!taskId.isEmpty());const auto req=window.id_;
        int component=6,phase=0;MaintenanceCaptureDriver driver;QTimer navigation;navigation.setInterval(15);
        connect(&navigation,&QTimer::timeout,&window,[&]{
            auto *d=driver.next(window,phase);if(!d)return;
            if(auto *input=qobject_cast<QInputDialog*>(d)){auto *combo=input->findChild<QComboBox*>();if(phase!=0||!combo||combo->count()!=8){driver.fail(window,phase,"missing actual transfer selector");return;}
                combo->setCurrentIndex(component);phase=1;driver.post(window,phase,input,"accept");return;}
            if(phase==1){
                auto *table=d->findChild<QTableWidget*>("storageAuthSessionTable");auto *detail=d->findChild<QLabel*>("storageAuthSessionDetail");auto *settings=d->findChild<QPushButton*>("storageAuthSettings");
                if(!table||!detail||!settings||table->rowCount()!=1||!table->item(0,0)||table->item(0,0)->text()!=taskId||!detail->text().contains(taskId)||!detail->text().contains(QStringLiteral("HTTP 401"))||!detail->text().contains(QStringLiteral("退出码 %1").arg(actualObservation.exit_code()))||!detail->text().contains(QStringLiteral("未发送凭据"))||!detail->text().contains(QStringLiteral("服务端来源未采集"))){driver.fail(window,phase,"wrong exact retained local client receipt");return;}
                QString text;for(auto *l:d->findChildren<QLabel*>())text+=l->text();
                if(text.contains("fixture-fetch-secret")||text.contains("fixture-push-secret")||text.contains("fixture-query-secret")||text.contains("push.invalid")||text.contains("fetch.invalid")||(component==7&&!text.contains(QStringLiteral("没有受限登录")))){driver.fail(window,phase,"credential or invented login observation");return;}
                if(component==7){
                    if(!d->windowTitle().startsWith("GD-150")||!text.contains(QStringLiteral("不是登录会话"))||!settings->isVisible()||!settings->isEnabled()){driver.fail(window,phase,"missing explicit unknown restricted-login/config boundary");return;}
                    // GD150-B is the actual no-login-session fallback, not a shell session screenshot.
                    if(!driver.capture(window,phase,d,"GD-150-no-login-session"))return;
                    phase=3;driver.post(window,phase,settings,"click");return;
                }
                if(!d->windowTitle().startsWith("GD-149")||!text.contains(QStringLiteral("服务器日志及 HTTP 服务端不可观测"))||!detail->text().contains(QStringLiteral("1 次请求"))){driver.fail(window,phase,"missing actual HTTP client-only source boundary");return;}
                if(!driver.capture(window,phase,d,"GD-149-client-only-observation"))return;
                phase=2;driver.post(window,phase,d,"reject");return;
            }
            if(phase==3&&d->findChild<QComboBox*>("connectionSecurityMode")){phase=2;driver.post(window,phase,d,"reject");return;}
            driver.fail(window,phase,"unexpected existing session view");
        });
        for(component=6;component<=7;++component){
            phase=0;driver.begin();navigation.start();QVERIFY(postModal(window.storageCapability_,"click"));
            QTRY_VERIFY2_WITH_TIMEOUT(!driver.problem.isEmpty()||(phase==2&&!window.active_),qPrintable(fixtureModalState(window,phase)),30000);
            navigation.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));QCOMPARE(window.id_,req);
            const auto after=audit.records();QCOMPARE(after.size(),records.size());for(int i=0;i<records.size();++i){QCOMPARE(after[i].id,records[i].id);QCOMPARE(after[i].state,records[i].state);}
        }
        QVERIFY(driver.captures==QSet<QString>({"GD-149-client-only-observation","GD-150-no-login-session"}));
        QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("selected-helper-forbidden")));

    }
    void configDraftPreviewNeverSavesOrRunsAlias(){
        QVERIFY(git({"config","--add","alias.inspect","status"}));
        const auto before=read(".git/config");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int step=0;bool risk=false,masked=false;
        QTimer driver;driver.setInterval(30);connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地配置编辑草稿")){
                auto *target=d->findChild<QComboBox*>("draftConfigTarget");auto *name=d->findChild<QLineEdit*>("draftAliasName");auto *value=d->findChild<QLineEdit*>("draftConfigValue");
                if(!target||!name||!value){d->reject();return;}
                target->setCurrentIndex(target->findData(gitdock::v1::CONFIG_DRAFT_ALIAS));name->setText("inspect");value->setText("!echo private-config > forbidden-config-ran");
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("核对只读草稿")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("本地配置草稿复核")){
                QString report;for(auto *l:d->findChildren<QLabel*>())report+=l->text();
                risk=report.contains(QStringLiteral("高风险"))&&report.contains(QStringLiteral("记录 1 条"));masked=!report.contains("private-config");step=2;d->accept();
            }else if(step==3&&d->windowTitle()==QStringLiteral("本地配置编辑草稿")){step=4;d->reject();}
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(30000);
        driver.start();window.configDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(step==2&&!window.active_,30000);QVERIFY(risk&&masked);
        auto id=window.id_;step=3;window.configDraft_->click();QCOMPARE(step,4);QCOMPARE(window.id_,id);driver.stop();watchdog.stop();
        QCOMPARE(read(".git/config"),before);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("forbidden-config-ran")));
    }

    void configDraftBooleanSameCountExternalChangeStopsSave_data(){QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);}
    void configDraftBooleanSameCountExternalChangeStopsSave(){
        QFETCH(QString,format);QVERIFY(git({"config","--local","--replace-all","pull.rebase","false"}));
        const auto head=read(".git/HEAD"),index=read(".git/index"),work=read("focus.txt"),original=read(".git/config");
        const auto globalPath=temp_.filePath("empty-global");QFile globalFile(globalPath);QVERIFY(globalFile.open(QIODevice::ReadOnly));const auto global=globalFile.readAll();globalFile.close();
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        QCOMPARE(QString::fromStdString(w.repo_.object_format()),format);
        gitdock::v1::ConfigDraftPreview observed,first;int receipts=0;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_config_draft()){observed=r.config_draft();if(++receipts==1)first=observed;}});
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        const auto requestBase=w.id_;QByteArray changed;int phase=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString&why){guard.fail(w,phase,why);};
            auto *save=d->findChild<QPushButton*>("draftConfigSaveBlocked");if(!save||save->isEnabled()){fail("save wrongly enabled");return;}
            if(phase==0||phase==3){
                auto *key=d->findChild<QComboBox*>("draftConfigTarget");auto *value=d->findChild<QLineEdit*>("draftConfigValue");auto *local=d->findChild<QCheckBox*>("draftConfigLocalOnly");auto *compare=d->findChild<QPushButton*>("draftConfigCompareBoolean");auto *cancel=d->findChild<QPushButton*>("draftConfigCancel");
                if(!key||!value||!local||!compare||!cancel||!local->isChecked()||local->isEnabled()||key->currentData().toInt()!=gitdock::v1::CONFIG_DRAFT_PULL_REBASE||!value->text().isEmpty()){fail("exact local editor controls");return;}
                value->setText("false");if(!compare->isEnabled()){fail("explicit valid boolean comparison unavailable");return;}
                if(phase==3){phase=4;guard.post(w,phase,cancel,"click");return;}
                phase=1;guard.post(w,phase,compare,"click");return;
            }
            auto *table=d->findChild<QTableWidget*>("draftConfigBooleanComparison");auto *state=d->findChild<QLabel*>("draftConfigCompareState");auto *scopes=d->findChild<QTableWidget*>("configDraftScopes");auto *again=d->findChild<QPushButton*>("draftConfigCompareAgain");
            if(!table||!state||!scopes||!again||table->rowCount()!=3||!observed.explicitly_compare_direct_boolean()||observed.tree_id()!=w.repo_.tree_id()||observed.current_count()!=1||table->item(2,1)->text()!="false"){fail("actual direct scope/draft comparison mismatch");return;}
            for(int row=1;row<4;++row)if(scopes->item(row,1)->text()!=QStringLiteral("未知（未读取）")){fail("unread layer claimed");return;}
            if(phase==1){
                if(receipts!=1||observed.observation_changed()||observed.previous_observation_request_id()||observed.current_boolean_values_size()!=1||observed.current_boolean_values(0)!=gitdock::v1::DIRECT_BOOLEAN_FALSE||table->item(0,1)->text()!=QStringLiteral("尚无")||table->item(1,1)->text()!="false"||read(".git/config")!=original){fail("actual original boolean observation mismatch");return;}
                if(!git({"config","--local","--replace-all","pull.rebase","true"})){fail("external native fixture edit failed");return;}changed=read(".git/config");
                if(changed==original){fail("external fixture edit unchanged");return;}phase=2;guard.post(w,phase,again,"click");return;
            }
            if(phase==2){
                if(receipts!=2||!observed.observation_changed()||observed.previous_observation_request_id()!=first.observation_request_id()||observed.previous_boolean_values_size()!=1||observed.previous_boolean_values(0)!=gitdock::v1::DIRECT_BOOLEAN_FALSE||observed.current_boolean_values_size()!=1||observed.current_boolean_values(0)!=gitdock::v1::DIRECT_BOOLEAN_TRUE||table->item(0,1)->text()!="false"||table->item(1,1)->text()!="true"||!state->text().contains(QStringLiteral("已停止保存"))||read(".git/config")!=changed){fail("same-count external update did not invalidate and compare actual values");return;}
                if(!guard.capture(w,phase,d,"GD-014-same-count-external-change"))return;
                phase=3;guard.post(w,phase,d,"reject");return;
            }
            fail("unexpected actual config comparison");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.configDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(postModal(w.configDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==4&&!w.active_),qPrintable(fixtureModalState(w,phase)),10000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(w.id_,requestBase+2);QCOMPARE(receipts,2);
        QVERIFY(guard.captures==QSet<QString>({"GD-014-same-count-external-change"}));
        QCOMPARE(read(".git/config"),changed);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);
        QVERIFY(globalFile.open(QIODevice::ReadOnly));QCOMPARE(globalFile.readAll(),global);
    }

    void configDraftLocalRemovalShowsOnlyObservedScopeAndRechecks(){
        QVERIFY(git({"config","--local","--add","pull.rebase","false"}));
        const auto first=read(".git/config"),head=read(".git/HEAD"),index=read(".git/index"),work=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int phase=0,expected=1;bool form=false,result=false,captured=false,canceled=false;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=guard.next(window,phase);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(window,phase,why);};
            auto *table=d->findChild<QTableWidget*>("configDraftScopes");
            auto *save=d->findChild<QPushButton*>("draftConfigSaveBlocked");
            auto unknown=[&]{if(!table||table->rowCount()!=4||table->columnCount()!=3)return false;
                for(int row=1;row<4;++row)if(!table->item(row,1)||!table->item(row,2)||table->item(row,1)->text()!=QStringLiteral("未知（未读取）")||!table->item(row,2)->text().contains(QStringLiteral("不推断")))return false;
                return true;};
            if(!save||save->isEnabled()||!unknown()){fail("scope table or blocked save missing");return;}
            if((phase==0||phase==2)&&d->objectName()=="configDraftEditor"){
                auto *key=d->findChild<QComboBox*>("draftConfigTarget");auto *value=d->findChild<QLineEdit*>("draftConfigValue");
                auto *remove=d->findChild<QCheckBox*>("draftConfigRemove"),*local=d->findChild<QCheckBox*>("draftConfigLocalOnly");
                auto *review=d->findChild<QPushButton*>("draftConfigReview");auto *cancel=d->findChild<QPushButton*>("draftConfigCancel");
                auto *hint=d->findChild<QLabel*>("draftConfigHint"),*args=d->findChild<QLabel*>("draftConfigActionPreview");
                if(!key||!value||!remove||!local||!review||!cancel||!hint||!args||!local->isChecked()||local->isEnabled()||key->currentData().toInt()!=gitdock::v1::CONFIG_DRAFT_PULL_REBASE||!value->text().isEmpty()||review->isEnabled()||remove->isChecked()){fail("initial exact local draft controls");return;}
                value->setText("false");remove->setChecked(true);
                form=!value->isEnabled()&&review->isEnabled()&&hint->text().contains(QStringLiteral("继承值及全局来源仍未知"))&&args->text().contains(QStringLiteral("移除"));
                if(!form){fail("remove is not mutually exclusive");return;}
                if(phase==2){canceled=true;++phase;if(!postModal(cancel,"click"))fail("could not queue cancel");return;}
                ++phase;if(!postModal(review,"click"))fail("could not queue review");return;
            }
            if(phase==1&&d->objectName()=="configDraftResult"){
                const auto local=table->item(0,1)->text(),projection=table->item(0,2)->text();QString report;for(auto *l:d->findChildren<QLabel*>())report+=l->text();
                result=local.contains(QStringLiteral("%1 条").arg(expected))&&projection.contains(QStringLiteral("%1 → 0 条").arg(expected))&&report.contains(QStringLiteral("实际继承值及来源未读取"))&&!report.contains(QStringLiteral("false"));
                if(!result){fail("actual direct count or unknown inheritance mismatch");return;}
                if(expected==1)captured=captureCommonFixture(d,"GD-014-local-remove-preview");
                auto *close=d->findChild<QPushButton*>("draftConfigResultClose");if(!close){fail("result close missing");return;}
                ++phase;if(!postModal(close,"click"))fail("could not queue result close");return;
            }
            fail("unexpected configuration dialog");
        });
        guard.begin();timer.start();QVERIFY(postModal(window.configDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!window.active_),qPrintable(fixtureModalState(window,phase)),30000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(form&&result&&captured);QCOMPARE(read(".git/config"),first);
        // A separate fixture actor adds another direct record. A fresh review
        // must reflect the new actual count, not a cached projection; no app write.
        QVERIFY(git({"config","--local","--add","pull.rebase","true"}));const auto changed=read(".git/config");QVERIFY(changed!=first);
        expected=2;phase=0;form=result=false;guard.begin();timer.start();QVERIFY(postModal(window.configDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!window.active_),qPrintable(fixtureModalState(window,phase)),30000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(form&&result);QCOMPARE(read(".git/config"),changed);
        const auto requests=window.id_;guard.begin();timer.start();QVERIFY(postModal(window.configDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==3&&!window.active_),qPrintable(fixtureModalState(window,phase)),15000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(canceled);QCOMPARE(window.id_,requests);
        QCOMPARE(read(".git/config"),changed);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);
    }

    void maintenanceRegistrationActualReadOnlyPlanAndCancel(){
        QVERIFY(git({"config","--add","maintenance.repo","unselected-private-value"}));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/config"),head=read(".git/HEAD"),index=read(".git/index");
        int stage=0;bool plan=false,raw=false,canceled=false,duplicate=false;MaintenanceCaptureDriver guard;QTimer driver;driver.setInterval(20);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=guard.next(window,stage);if(!d)return;
            // The raw button opens a nested QMessageBox::exec(). Calling it
            // synchronously from this same timer prevents the timer from
            // driving the child modal. Queue each actual action instead.
            auto fail=[&](const QString &why){guard.fail(window,stage,why);};
            if(auto *box=qobject_cast<QMessageBox*>(d)){
                if(stage!=2||!identifiedMessage(box,"maintenanceRegistrationRawReceipt",QStringLiteral("原任务脱敏记录"))||box->icon()!=QMessageBox::Information){fail("unexpected registration receipt modal");return;}
                raw=box->text().contains(QStringLiteral("精确记录 0 → 1"))&&!box->text().contains("unselected-private-value");
                auto *close=box->button(QMessageBox::Close);if(!raw||!close||!close->isEnabled()){fail("actual redacted receipt or close action mismatch");return;}
                stage=3;guard.post(window,stage,close,"click");return;
            }
            if(auto *operation=d->findChild<QComboBox*>("maintenanceRegistrationOperation")){
                if(d->windowTitle()!=QStringLiteral("大型仓库维护诊断")){fail("unexpected maintenance registration selector");return;}
                const auto selected=operation->findData(gitdock::v1::MAINT_REG_REGISTER);
                if(selected<0){fail("actual registration choice absent");return;}
                operation->setCurrentIndex(selected);
                if(stage==0||stage==5){
                    auto *preview=d->findChild<QPushButton*>("maintenanceRegistrationPreview");
                    if(!preview||!preview->isEnabled()){fail("actual registration preview action absent");return;}
                    stage=stage==0?1:6;guard.post(window,stage,preview,"click");return;
                }
                if(stage==4){canceled=true;stage=5;guard.post(window,stage,d,"reject");return;}
                fail("unexpected registration selector phase");return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("maintenanceRegistrationRows")){
                if(d->windowTitle()!=QStringLiteral("本地注册变更复核")){fail("unexpected registration result identity");return;}
                QString all;for(auto *label:d->findChildren<QLabel*>())all+=label->text();
                if(stage==1){
                    plan=rows->rowCount()==1&&rows->columnCount()==3&&rows->item(0,1)&&rows->item(0,1)->text().contains(QStringLiteral("未探测"))&&all.contains(QStringLiteral("0 → 1"))&&!all.contains("unselected-private-value");
                    auto *showRaw=d->findChild<QPushButton*>("maintenanceRegistrationRaw");
                    if(!plan||!showRaw||!showRaw->isEnabled()){fail("actual registration plan or raw action mismatch");return;}
                    if(!guard.capture(window,stage,d,"GD-019"))return;
                    stage=2;guard.post(window,stage,showRaw,"click");return;
                }
                auto *close=d->findChild<QPushButton*>("maintenanceRegistrationClose");
                if(!close||!close->isEnabled()){fail("actual registration close action absent");return;}
                if(stage==3){stage=4;guard.post(window,stage,close,"click");return;}
                if(stage==6){
                    duplicate=rows->rowCount()==3&&rows->columnCount()==3&&rows->item(2,2)&&rows->item(2,2)->text()==QStringLiteral("重复精确值")&&all.contains(QStringLiteral("2 → 2"))&&all.contains(QStringLiteral("重复登记"))&&!all.contains("unselected-private-value");
                    if(!duplicate){fail("actual duplicate-registration refusal mismatch");return;}
                    stage=7;guard.post(window,stage,close,"click");return;
                }
                fail("unexpected registration result phase");return;
            }
            fail("unexpected registration modal");
        });
        auto start=[&]{guard.begin();driver.start();guard.post(window,stage,window.maintenanceConfig_,"click");};
        start();QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!window.active_),qPrintable(fixtureModalState(window,stage)),35000);driver.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(plan&&raw);
        QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);
        start();QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(canceled&&stage==5&&!window.active_),qPrintable(fixtureModalState(window,stage)),35000);driver.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(read(".git/config"),before);
        const auto canonical=QString::fromStdString(window.repo_.root());QVERIFY(git({"config","--add","maintenance.repo",canonical}));QVERIFY(git({"config","--add","maintenance.repo",canonical}));
        const auto seeded=read(".git/config");start();QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==7&&!window.active_),qPrintable(fixtureModalState(window,stage)),35000);driver.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(duplicate);
        QCOMPARE(read(".git/config"),seeded);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/index"),index);
    }

    void maintenanceAndBatchReadOnlyChecks(){
        QVERIFY(git({"config","--add","maintenance.repo","private-path"}));
        QVERIFY(git({"config","--add","maintenance.repo","private-path"}));
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/config");const auto index=read(".git/index");
        // Recent rows persist the exact native Open response, not the Qt
        // fixture's input spelling. Independently verify the open root is
        // this generated directory before selecting its exact stored row.
        const auto openedRoot=QString::fromStdString(window.repo_.root());
        const auto missingPath=temp_.filePath("missing-batch-fixture");
        auto canonicalFixture=[](const QString &path){
            auto result=QDir::fromNativeSeparators(QFileInfo(path).canonicalFilePath());
#ifdef Q_OS_WIN
            if(result.startsWith("//?/")&&result.size()>7&&result[5]==':'&&result[6]=='/')result=result.mid(4);
#endif
            return result;
        };
        QVERIFY(!openedRoot.isEmpty());const auto fixtureCanonical=canonicalFixture(root_);QVERIFY(!fixtureCanonical.isEmpty());QCOMPARE(canonicalFixture(openedRoot),fixtureCanonical);QVERIFY(!QFileInfo::exists(missingPath));
        bool maintenance=false,batch=false,changedSelection=false,captured=false;int step=0;QString problem;QElapsedTimer deadline;deadline.start();
        QTimer driver;driver.setInterval(30);
        connect(&driver,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="batch fixture watchdog: "+fixtureModalState(window,step);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,step);unwindFixtureModals();};
            if(step==0&&d->windowTitle()==QStringLiteral("大型仓库维护诊断")){
                auto *t=d->findChild<QTableWidget*>();maintenance=t&&t->rowCount()>=3&&t->columnCount()>=2&&t->item(0,1)&&t->item(2,1)&&t->item(0,1)->text()=="2"&&t->item(2,1)->text()=="1";if(!maintenance){fail("actual legacy maintenance metadata mismatch");return;}step=1;if(!postModal(d,"accept"))fail("cannot queue legacy dialog close");
            }else if(step==2){
                auto *t=d->findChild<QTableWidget*>("batchRepositoryResults");if(!t)return;int goodRow=-1,missingRow=-1;
                for(int i=0;i<t->rowCount();++i)if(t->item(i,0)){if(t->item(i,0)->text()==openedRoot){if(goodRow>=0){fail("duplicate exact Open row");return;}goodRow=i;}if(t->item(i,0)->text()==missingPath){if(missingRow>=0){fail("duplicate missing fixture row");return;}missingRow=i;}}
                if(goodRow<0||missingRow<0){fail(QStringLiteral("actual selected repository rows absent: %1 entries; exact Open root selected=%2; missing fixture selected=%3").arg(t->rowCount()).arg(goodRow>=0).arg(missingRow>=0));return;}t->item(goodRow,0)->setCheckState(Qt::Checked);
                for(auto *b:d->findChildren<QCheckBox*>())b->setChecked(true);
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("确认信任并检查选定仓库")&&b->isEnabled()){
                    b->click(); // actual independent start; intentionally change selection before event-loop response
                    t->item(missingRow,0)->setCheckState(Qt::Checked);changedSelection=b->isEnabled()&&t->item(goodRow,3)&&t->item(goodRow,3)->text()==QStringLiteral("选择变化，已取消");
                    if(!changedSelection){fail("actual in-flight selection invalidation absent");return;}step=3;if(!postModal(b,"click"))fail("cannot queue second actual batch run");return;
                }fail("missing enabled batch run control");
            }else if(step==3){
                auto *t=d->findChild<QTableWidget*>("batchRepositoryResults");if(!t)return;for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("确认信任并检查选定仓库")&&!b->isEnabled())return;
                bool good=false,bad=false,goodTerminal=false,badTerminal=false;for(int i=0;i<t->rowCount();++i){if(!t->item(i,0)||!t->item(i,3))continue;const auto path=t->item(i,0)->text(),result=t->item(i,3)->text();const bool receipt=!t->item(i,3)->data(Qt::UserRole).toString().isEmpty();goodTerminal|=path==openedRoot&&receipt;badTerminal|=path==missingPath&&receipt;good|=path==openedRoot&&(result==QStringLiteral("索引摘要成功")||result==QStringLiteral("有界原始状态成功"))&&receipt;bad|=path==missingPath&&result==QStringLiteral("目录不可达")&&receipt;}
                if(!goodTerminal||!badTerminal)return; // queued start or a real independent result is still pending
                batch=good&&bad;if(!batch){fail("actual named batch success/error receipt mismatch");return;}captured=captureCommonFixture(d,"GD-020");if(!captured){fail("GD020 actual capture failed");return;}step=4;if(!postModal(d,"accept"))fail("cannot queue batch closure");
            }
        });
        driver.start();QVERIFY(postModal(window.maintenanceConfig_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(maintenance&&!window.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(window,step)),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        window.saveRecent(missingPath);const auto id=window.id_;const auto tree=window.repo_.tree_id();step=2;deadline.restart();QVERIFY(postModal(window.batchCheck_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(step==4&&batch&&!window.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(window,step)),35000);driver.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(batch&&changedSelection&&captured);QCOMPARE(window.id_,id);QCOMPARE(window.repo_.tree_id(),tree);
        QCOMPARE(read(".git/config"),before);QCOMPARE(read(".git/index"),index);
    }

    void commandCenterUsesRealContextAndNeverRunsFreeCommands(){
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *command=window.findChild<QPushButton*>("commandCenter");QVERIFY(command);
        const auto original=window.id_;const auto before=read(".git/config");
        bool unknown=false,doc=false,returned=false,structured=false,installedUnknown=false;int step=0;
        QTimer driver;driver.setInterval(30);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto *search=d->findChild<QLineEdit*>("commandSearch");
            auto *table=d->findChild<QTableWidget*>("commandResults");
            if(step==0&&search&&table){
                search->setText("git log --unknown");unknown=table->rowCount()==0;
                search->setText("GD-001");returned=table->rowCount()==1;
                auto *installed=d->findChild<QCheckBox*>("installedHelpOnly");
                if(installed){installed->setChecked(true);installedUnknown=table->rowCount()==0;installed->setChecked(false);}
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("打开帮助")){step=1;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==1&&d->windowTitle()==QStringLiteral("内置简要帮助")){doc=true;step=2;d->accept();}
            else if(step==2&&search){returned&=search->text()=="GD-001";
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("结构化入口 / 参数")){step=6;QTimer::singleShot(0,b,&QPushButton::click);break;}
            }else if(step==6&&d->windowTitle()==QStringLiteral("高级参数 · 结构化业务入口")){
                auto *params=d->findChild<QTableWidget*>();structured=params&&params->item(0,1)&&params->item(0,1)->text()=="log";step=7;d->reject();
            }else if(step==7&&search){step=3;d->reject();}
            else if(step==4&&search&&table){
                search->setText("GD-002");
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("打开业务入口")){step=5;b->click();break;}
            }
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(15000);driver.start();command->click();QCOMPARE(step,3);QVERIFY(unknown&&doc&&returned&&structured&&installedUnknown);
        QCOMPARE(window.id_,original);QCOMPARE(window.pages_->currentWidget(),window.historyPage_);
        step=4;command->click();QCOMPARE(step,5);QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QCOMPARE(window.pages_->currentWidget(),window.workspacePage_);QVERIFY(!window.stagedList_.snapshot_id().empty());
        driver.stop();watchdog.stop();QCOMPARE(read(".git/config"),before);
    }

    void initializationFormIsReadOnlyAndDoesNotTouchSource(){
        const auto source=temp_.filePath(QStringLiteral("new source %1").arg(fixture_));
        QVERIFY(QDir().mkdir(source));QFile sourceFile(QDir(source).filePath("existing.txt"));
        QVERIFY(sourceFile.open(QIODevice::WriteOnly));QCOMPARE(sourceFile.write("original"),qint64(8));sourceFile.close();
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.pages_->setCurrentWidget(window.recentPage_);
        auto *entry=window.findChild<QPushButton*>("initRepository");QVERIFY(entry);
        const auto before=window.id_;
        QTimer::singleShot(0,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});
        entry->click();QCOMPARE(window.id_,before);
        bool entered=false,trust=false,result=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *b=qobject_cast<QMessageBox*>(d)){
                trust=true;if(auto *yes=b->button(QMessageBox::Yes))yes->click();else d->reject();return;
            }
            if(auto *path=d->findChild<QLineEdit*>("initPath")){
                path->setText(source);auto *branch=d->findChild<QLineEdit*>("initBranch");
                auto *check=d->findChild<QPushButton*>("initCheck");
                if(path&&branch&&check){branch->setText("main");entered=true;check->click();}else d->reject();return;
            }
            if(auto *table=d->findChild<QTableWidget*>("initPreviewRows")){
                result=table->rowCount()==2&&table->columnCount()==3&&table->item(0,0)->text()==".git"
                    &&table->item(0,2)->text().contains(QStringLiteral("未创建"))
                    &&table->item(1,0)->text()=="existing.txt"&&table->item(1,2)->text()==QStringLiteral("保留");
                bool matchedPath=false;for(auto *l:d->findChildren<QLabel*>())if(l->text().contains(source))matchedPath=true;
                result=result&&matchedPath;if(result)captured=captureCommonFixture(d,"GD-012");
            }
            d->accept();
        });
        timer.start();entry->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);timer.stop();
        QVERIFY(entered&&trust);QCOMPARE(window.id_,before+1);
#ifdef Q_OS_LINUX
        QVERIFY(result&&captured);
#else
        QVERIFY(!result);QVERIFY(window.status_->text().contains(QStringLiteral("尚未通过安全初始化验证")));
#endif
        QVERIFY(!QFileInfo::exists(QDir(source).filePath(".git")));
        QVERIFY(sourceFile.open(QIODevice::ReadOnly));QCOMPARE(sourceFile.readAll(),QByteArray("original"));
    }

#ifdef Q_OS_LINUX
    void initializationExistingAndChangedTargetActual_data(){QTest::addColumn<QString>("format");QTest::addColumn<bool>("existing");for(auto f:{"sha1","sha256"})for(bool e:{true,false})QTest::newRow(qPrintable(QString::fromLatin1(f)+(e?"-existing":"-changed")))<<QString::fromLatin1(f)<<e;}
    void initializationExistingAndChangedTargetActual(){
        QFETCH(QString,format);QFETCH(bool,existing);
        const auto target=existing?root_:temp_.filePath(QStringLiteral("init changed target %1").arg(fixture_));
        QFile targetFile(QDir(target).filePath("existing.txt"));
        if(!existing){QVERIFY(QDir().mkdir(target));QVERIFY(targetFile.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(targetFile.write("before"),qint64(6));targetFile.close();}
        const auto index=read(".git/index"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),config=read(".git/config"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.pages_->setCurrentWidget(w.recentPage_);auto *entry=w.findChild<QPushButton*>("initRepository");QVERIFY(entry);
        gitdock::v1::InitPreflight observed,first;int receipts=0,opens=0;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_init_preflight()){observed=r.init_preflight();++receipts;if(receipts==1)first=observed;}if(r.has_repository())++opens;});
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        int phase=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString&why){guard.fail(w,phase,why);};
            if(phase==0){auto *path=d->findChild<QLineEdit*>("initPath");auto *branch=d->findChild<QLineEdit*>("initBranch");auto *f=d->findChild<QComboBox*>("initFormat");auto *check=d->findChild<QPushButton*>("initCheck");
                if(!path||!branch||!f||!check){fail("actual initialization form missing");return;}path->setText(target);branch->setText("main");f->setCurrentIndex(f->findData(format));
                phase=1;guard.post(w,phase,check,"click");return;}
            if(phase==1){auto *trust=qobject_cast<QMessageBox*>(d);if(!trust||trust->objectName()!="initPreflightConsent"||!trust->text().contains(target)||trust->defaultButton()!=trust->button(QMessageBox::Cancel)){fail("actual selected preflight consent mismatch");return;}
                phase=2;guard.post(w,phase,trust->button(QMessageBox::Yes),"click");return;}
            if(phase==2){auto *table=d->findChild<QTableWidget*>("initPreviewRows");auto *dir=d->findChild<QLabel*>("initObservedDirectory");
                if(receipts!=1||!table||!dir||dir->accessibleDescription()!=target||observed.directory()!=target.toStdString()||!observed.read_only()||observed.production_create_available()||observed.snapshot_id().size()!=64){fail("actual typed selected preflight mismatch");return;}
                if(existing){
                    auto *marker=d->findChild<QLabel*>("initObservedExistingHead");auto *open=d->findChild<QPushButton*>("initOpenExistingVerified");
                    if(observed.state()!=gitdock::v1::INIT_PREFLIGHT_EXISTING_DIRECT_MARKER||observed.observed_head()!="ref: refs/heads/main"||!marker||marker->accessibleDescription()!=QStringLiteral("ref: refs/heads/main")||!open||!open->isEnabled()||d->findChild<QPushButton*>("initRecheckSnapshot")||table->rowCount()!=1||table->item(0,0)->text()!=".git"||!table->item(0,2)->text().contains(QStringLiteral("禁止重新初始化"))){fail("actual existing marker/open route mismatch");return;}
                    if(!guard.capture(w,phase,d,"GD-012-existing-blocked"))return;phase=3;guard.post(w,phase,open,"click");return;
                }
                auto *recheck=d->findChild<QPushButton*>("initRecheckSnapshot");if(observed.state()!=gitdock::v1::INIT_PREFLIGHT_SOURCE_OBSERVED||!recheck||table->rowCount()!=2){fail("actual fresh source observation mismatch");return;}
                // External test actor changes same-sized source bytes after the
                // real scan, before explicit recheck; no product writer.
                if(!targetFile.open(QIODevice::WriteOnly|QIODevice::Truncate)||targetFile.write("change")!=6){fail("fixture external replacement failed");return;}targetFile.close();
                phase=3;guard.post(w,phase,recheck,"click");return;
            }
            if(phase==3&&existing){auto *trust=qobject_cast<QMessageBox*>(d);if(!trust||trust->objectName()!="initExistingOpenConsent"||!trust->text().contains(target)||trust->defaultButton()!=trust->button(QMessageBox::Cancel)){fail("separate actual exact-root Open consent missing");return;}
                phase=4;guard.post(w,phase,trust->button(QMessageBox::Yes),"click");return;}
            if(phase==3&&!existing){
                auto *conflict=d->findChild<QLabel*>("initConflictState");auto *dir=d->findChild<QLabel*>("initObservedDirectory");auto *table=d->findChild<QTableWidget*>("initPreviewRows");
                if(receipts!=2||observed.state()!=gitdock::v1::INIT_PREFLIGHT_TARGET_CONFLICT||observed.previous_snapshot_id()!=first.snapshot_id()||!observed.snapshot_id().empty()||observed.production_create_available()||!conflict||!dir||dir->accessibleDescription()!=target||!table||table->rowCount()!=1||table->item(0,0)->text()!=target||d->findChild<QPushButton*>("initOpenExistingVerified")||d->findChild<QPushButton*>("initRecheckSnapshot")){fail("actual stale conflict target or disabled writer mismatch");return;}
                if(!guard.capture(w,phase,d,"GD-012-target-conflict"))return;phase=4;guard.post(w,phase,d,"reject");return;
            }
            fail("unexpected initializer modal");
        });
        guard.begin();timer.start();QVERIFY(postModal(entry,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==4&&!w.active_&&(!existing||opens==1)),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        QVERIFY(guard.captures==QSet<QString>({existing?QStringLiteral("GD-012-existing-blocked"):QStringLiteral("GD-012-target-conflict")}));
        if(existing){QVERIFY(w.hasRepo_);QCOMPARE(QString::fromStdString(w.repo_.root()),target);QCOMPARE(QString::fromStdString(w.repo_.object_format()),format);QCOMPARE(opens,1);}
        else{QCOMPARE(opens,0);QVERIFY(!QFileInfo::exists(QDir(target).filePath(".git")));QVERIFY(targetFile.open(QIODevice::ReadOnly));QCOMPARE(targetFile.readAll(),QByteArray("change"));}
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),work);
    }
#endif

    void repositoryStructureSelectsTrustedLinkedTreeWithoutSwitching(){
        const auto linked=temp_.filePath(QStringLiteral("structure linked %1").arg(fixture_));
        QVERIFY(git({"worktree","add","-qb","structure-linked",linked,"HEAD"}));
        const auto before=read(".git/index"),work=read("focus.txt");
        MainWindow window;window.resize(1100,650);window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto tree=window.repo_.tree_id();
        window.repoOverview_->click();
        QCOMPARE(window.pages_->currentWidget(),window.structurePage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QVERIFY2(window.structurePanel_,qPrintable(window.status_->text()));
        auto *table=window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");
        auto *rows=window.structurePanel_->findChild<QTableWidget*>("repositoryStructureWorktrees");
        QVERIFY(table&&rows);QCOMPARE(table->rowCount(),8);QCOMPARE(table->columnCount(),3);
        const auto firstIndex=table->item(3,1)->text(),objects=table->item(4,1)->text(),refStorage=table->item(6,1)->text();
        QVERIFY(!firstIndex.isEmpty()&&!objects.isEmpty());int chosen=-1;
        for(int i=0;i<rows->rowCount();++i)if(rows->item(i,1)->text()=="refs/heads/structure-linked"){chosen=i;break;}
        QVERIFY(chosen>=0);
        // QTableView::selectRow selects the row and may change the
        // current index to its first column. Set the exact copy cell AFTER
        // row selection, without changing that row's selection.
        rows->selectRow(chosen);rows->setCurrentCell(chosen,1,QItemSelectionModel::NoUpdate);
        QCOMPARE(rows->currentRow(),chosen);QCOMPARE(rows->currentColumn(),1);
        QCOMPARE(rows->currentItem(),rows->item(chosen,1));QVERIFY(rows->item(chosen,1)->isSelected());
        auto *registrationCopy=rows->findChild<QAction*>("repositoryStructureCopyRegistration");QVERIFY(registrationCopy&&registrationCopy->isEnabled());
        QCOMPARE(rows->item(chosen,1)->text(),QStringLiteral("refs/heads/structure-linked"));
        QCOMPARE(rows->item(chosen,1)->data(Qt::AccessibleTextRole).toString(),QStringLiteral("refs/heads/structure-linked"));
        QVERIFY(rows->item(chosen,1)->toolTip().contains(QStringLiteral("refs/heads/structure-linked")));
        QApplication::clipboard()->setText("fixture-copy-sentinel");registrationCopy->trigger();
        QCOMPARE(QApplication::clipboard()->text(),QStringLiteral("refs/heads/structure-linked"));
        rows->setCurrentCell(chosen,0);rows->selectRow(chosen);
        auto *select=window.structurePanel_->findChild<QPushButton*>("repositoryStructureSelect");QVERIFY(select&&select->isEnabled());
        auto *queryScroll=window.structurePanel_->findChild<QScrollArea*>("repositoryStructureQueryScroll");QVERIFY(queryScroll);
        queryScroll->ensureWidgetVisible(select,0,0);
        QTRY_VERIFY(queryScroll->viewport()->rect().contains(select->mapTo(queryScroll->viewport(),select->rect().center())));
        QCOMPARE(window.size(),QSize(1100,650));
        bool trusted=false;QTimer::singleShot(0,&window,[&]{
            if(auto *b=qobject_cast<QMessageBox*>(QApplication::activeModalWidget()))if(auto *yes=b->button(QMessageBox::Yes)){trusted=true;yes->click();}
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});
        watchdog.start(5000);select->click();watchdog.stop();QVERIFY(trusted);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QVERIFY2(window.structurePanel_,qPrintable(window.status_->text()));
        table=window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");QVERIFY(table);QCOMPARE(table->rowCount(),8);
        QVERIFY(table->item(3,1)->text()!=firstIndex);QCOMPARE(table->item(4,1)->text(),objects);QCOMPARE(table->item(6,1)->text(),refStorage);
        QCOMPARE(table->item(7,1)->text(),QStringLiteral("关联工作树"));
        QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QVERIFY(window.pages_->currentWidget()==window.structurePage_&&window.structurePanel_->isVisible());
        // The actual CI57 1100x650 fixture retained all cells but location
        // was squeezed to ~30px by unresponsive fixed item/status widths.
        // Check real viewport geometry, the visible path row height, and
        // exact selection/copy, not merely that cell data exists.
        auto *split=window.structurePanel_->findChild<QSplitter*>("repositoryStructureSplit");QVERIFY(split);
        auto checkGeometry=[&]{
            return split->sizes().size()==2&&split->sizes()[1]>split->sizes()[0]&&
                table->columnWidth(1)>=146&&table->columnWidth(1)>table->columnWidth(0)&&
                table->columnWidth(1)>table->columnWidth(2)&&table->horizontalScrollBar()->maximum()==0;
        };
        QTRY_VERIFY_WITH_TIMEOUT(checkGeometry(),5000);
        const auto narrowWidth=table->columnWidth(1);
        const auto linkedIndex=table->item(3,1)->text();QCOMPARE(table->item(3,1)->toolTip(),linkedIndex);
        if(table->fontMetrics().horizontalAdvance(linkedIndex)>narrowWidth-18)
            QTRY_VERIFY(table->rowHeight(3)>=2*table->fontMetrics().lineSpacing()+12);
        auto *copy=window.structurePanel_->findChild<QPushButton*>("repositoryStructureCopy");QVERIFY(copy);
        table->setCurrentCell(3,1);table->selectRow(3);QTRY_VERIFY(copy->isEnabled());copy->click();
        QCOMPARE(QApplication::clipboard()->text(),linkedIndex);
        table->setCurrentCell(0,1);table->selectRow(0);table->scrollToTop();QVERIFY(captureCommonFixture(&window,"GD-013"));
        window.resize(1600,900);QTRY_VERIFY_WITH_TIMEOUT(checkGeometry()&&table->columnWidth(1)>narrowWidth+100,5000);
        QCOMPARE(window.size(),QSize(1600,900));QVERIFY(captureCommonFixture(&window,"GD-013-wide"));
        window.resize(1100,650);QTRY_VERIFY_WITH_TIMEOUT(checkGeometry(),5000);
        QCOMPARE(window.size(),QSize(1100,650));
        auto *refresh=window.structurePanel_->findChild<QPushButton*>("repositoryStructureRefresh");QVERIFY(refresh);
        refresh->click();QVERIFY(window.active_);
        for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){b->click();break;}
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QVERIFY(window.hasRepo_);QVERIFY(!window.structurePanel_);
        QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
    }

    void recentRelocationIsExplicitAndRemovalNeverDeletesFiles(){
        QString old;
        {
            MainWindow first;first.show();first.gitPath_=git_;first.pendingOpen_=root_;first.core_.start();
            QTRY_VERIFY_WITH_TIMEOUT(first.hasRepo_&&!first.active_,30000);old=QString::fromStdString(first.repo_.root());
            first.pages_->setCurrentWidget(first.recentPage_);
            for(int i=0;i<first.recents_->rowCount();++i)if(first.recents_->item(i,0)->data(Qt::UserRole).toString()==old)first.recents_->setCurrentCell(i,0);
            QVERIFY(first.recents_->currentItem());QCOMPARE(first.recents_->currentItem()->data(Qt::UserRole).toString(),old);
            first.recentFavorite_->setChecked(true);
            QVERIFY(QSettings().value("recentFavorites").toStringList().contains(old));
        }
        const auto moved=temp_.filePath(QStringLiteral("relocated source %1").arg(fixture_));
        QVERIFY(QDir().rename(root_,moved));root_=moved;
        MainWindow window;window.resize(1100,650);window.show();window.activateWindow();window.gitPath_=git_;
        for(int i=0;i<window.recents_->rowCount();++i)if(window.recents_->item(i,0)->data(Qt::UserRole).toString()==old)window.recents_->setCurrentCell(i,0);
        QVERIFY(window.recentObserved_->text().contains(QStringLiteral("目录已失效")));
        const auto oldList=QSettings().value("recents"),oldFavorites=QSettings().value("recentFavorites"),oldMetadata=QSettings().value("recentObserved");
        const auto index=read(".git/index"),head=read(".git/HEAD"),config=read(".git/config");
        bool disclosed=false;QTimer::singleShot(0,&window,[&]{if(auto *b=qobject_cast<QMessageBox*>(QApplication::activeModalWidget())){
            disclosed=b->text().contains(QStringLiteral("旧最近记录"))&&b->text().contains(QStringLiteral("尚未证明新旧为同一仓库"));
            if(auto *cancel=b->button(QMessageBox::Cancel))cancel->click();
        }});
        window.authorizeOpen(moved,old);QVERIFY(disclosed&&!window.hasRepo_);
        QCOMPARE(QSettings().value("recents"),oldList);QCOMPARE(QSettings().value("recentFavorites"),oldFavorites);QCOMPARE(QSettings().value("recentObserved"),oldMetadata);
        // A subdirectory can open its containing Git repo, but may not
        // implicitly replace a historic preference for a different root.
        const auto nested=QDir(moved).filePath("nested-directory");QVERIFY(QDir().mkpath(nested));
        QTimer::singleShot(0,&window,[&]{if(auto *b=qobject_cast<QMessageBox*>(QApplication::activeModalWidget()))if(auto *yes=b->button(QMessageBox::Yes))yes->click();});
        window.authorizeOpen(nested,old);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.hasRepo_&&!window.relocateFrom_.size(),30000);
        QVERIFY(window.status_->text().contains(QStringLiteral("重新定位未完成")));
        QCOMPARE(QSettings().value("recents"),oldList);QCOMPARE(QSettings().value("recentFavorites"),oldFavorites);QCOMPARE(QSettings().value("recentObserved"),oldMetadata);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/config"),config);
        QTimer::singleShot(0,&window,[&]{if(auto *b=qobject_cast<QMessageBox*>(QApplication::activeModalWidget()))if(auto *yes=b->button(QMessageBox::Yes))yes->click();});
        window.authorizeOpen(moved,old);QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto now=QString::fromStdString(window.repo_.root());
        QVERIFY(!QSettings().value("recents").toStringList().contains(old));QVERIFY(QSettings().value("recentFavorites").toStringList().contains(now));
        window.pages_->setCurrentWidget(window.recentPage_);
        for(int i=0;i<window.recents_->rowCount();++i)if(window.recents_->item(i,0)->data(Qt::UserRole).toString()==now)window.recents_->setCurrentCell(i,0);
        auto *recentScroll=window.findChild<QScrollArea*>("recentDetailScroll");QVERIFY(recentScroll);
        recentScroll->ensureWidgetVisible(window.recentRemove_,0,0);
        QTRY_VERIFY(recentScroll->viewport()->rect().contains(window.recentRemove_->mapTo(recentScroll->viewport(),window.recentRemove_->rect().center())));
        QCOMPARE(window.size(),QSize(1100,650));QVERIFY(captureCommonFixture(&window,"GD-010"));
        window.recentRemove_->click();QVERIFY(!QSettings().value("recents").toStringList().contains(now));QVERIFY(QFileInfo::exists(QDir(root_).filePath(".git")));
        QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void opensActualPausedRebaseIntoReadOnlyRecoveryContext(){
        QVERIFY(git({"add","--","focus.txt"}));QVERIFY(git({"commit","-qm","working base"}));QVERIFY(git({"branch","topic"}));
        QVERIFY(write("focus.txt","main side\n"));QVERIFY(git({"commit","-qam","main divergence"}));
        QVERIFY(git({"switch","topic"}));QVERIFY(write("focus.txt","topic side\n"));QVERIFY(git({"commit","-qam","topic divergence"}));
        QVERIFY(!git({"rebase","--merge","main"}));
        QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());
        const auto before=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;
        bool summary=false,detail=false,failed=false,timedOut=false;int stage=0;
        QTimer driver;driver.setInterval(20);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){QTimer::singleShot(0,d,&QDialog::reject);return;}
            if(auto *status=d->findChild<QLabel*>("recoveryLiveStatus")){
                auto *view=d->findChild<QPushButton*>("recoveryLiveView");
                if(stage==1)return; // previously queued observed click
                summary=stage==0&&window.pages_->currentWidget()==window.recoveryPage_&&window.recoveryObserved_->text().contains("rebase")&&
                    view&&view->isEnabled()&&status->text().contains(QStringLiteral("第 1 / 1 步"))&&status->text().contains(QStringLiteral("1 个未合并路径"));
                if(!summary){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                stage=1;QTimer::singleShot(0,view,&QPushButton::click);return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows")){
                if(stage==2)return; // previously queued explicit close
                auto *close=d->findChild<QPushButton*>("recoveryLiveClose");const int width=window.repo_.object_format()=="sha256"?64:40;
                detail=stage==1&&window.pages_->currentWidget()==window.recoveryPage_&&close&&rows->rowCount()==1&&rows->columnCount()==4&&
                    rows->item(0,0)&&rows->item(0,0)->text()=="focus.txt";
                for(int col=1;detail&&col<4;++col){auto *item=rows->item(0,col);detail=item&&item->text().size()==width;}
                if(!detail){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                stage=2;QTimer::singleShot(0,close,&QPushButton::click);return;
            }
            failed=true;QTimer::singleShot(0,d,&QDialog::reject);
        });
        // Existing 30s assertion budget also unwinds nested modal event loops,
        // so a missing/incorrect UI cannot hang the whole ctest executable.
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{
            timedOut=true;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))QTimer::singleShot(0,d,&QDialog::reject);
        });
        watchdog.start(30000);driver.start();window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT((stage==2||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),30000);
        driver.stop();watchdog.stop();
        QVERIFY2(!failed&&!timedOut&&summary&&detail&&stage==2,"automatic read-only recovery summary/detail did not complete");
        QVERIFY(window.hasRepo_);QVERIFY(!window.recoveryAutoPending_);
        QCOMPARE(window.pages_->currentWidget(),window.recoveryPage_);QVERIFY(window.recoveryObserved_->text().contains("rebase"));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);
    }

    void pinnedOwnedFlow02LostReceipt_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedOwnedFlow02LostReceipt(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict generated local receiver profile requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        QFETCH(QString,format);MainWindow w;w.show();w.gitPath_=git_;
        auto *entry=w.findChild<QPushButton*>("ownedRemoteEntry");auto *auditEntry=w.findChild<QPushButton*>("taskAuditButton");auto *upstreamEntry=w.findChild<QPushButton*>("ownedUpstreamEntry");QVERIFY(entry&&auditEntry&&upstreamEntry);
        QString workspace,plan,candidate,generated,source,receiver;struct Cleanup{QString &id;~Cleanup(){if(!QRegularExpression("^[A-Za-z0-9]{16}$").match(id).hasMatch())return;QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&QFileInfo(d.path()).isDir()&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        auto bytes=[](const QString &p){QFile f(p);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        auto seal=[&](const QString &base){QMap<QString,QByteArray> out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),f.readAll());}return out;};
        auto ref=[&]{return QDir(receiver).filePath("refs/heads/main");};
        auto refId=[&]{struct stat m{};if(::lstat(QFile::encodeName(ref()).constData(),&m)!=0||!S_ISREG(m.st_mode))return std::array<quint64,4>{};return std::array<quint64,4>{quint64(m.st_dev),quint64(m.st_ino),quint64(m.st_mtim.tv_sec),quint64(m.st_mtim.tv_nsec)};};
        auto post=[](QAbstractButton *b){if(b)QMetaObject::invokeMethod(b,"click",Qt::QueuedConnection);};
        auto nativeSource=[&](const QStringList &args){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");p.setProcessEnvironment(env);p.setWorkingDirectory(source);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0"}+args);if(!p.waitForFinished(15000)||p.exitCode()!=0)return QByteArray{};return p.readAllStandardOutput();};
        QMap<QString,QByteArray> sourceBefore,receiverAfter;std::array<quint64,4> receiverIdentity{};QPointer<CoreClient> sender;QPointer<QDialog> sendingDialog;
        int phase=0;bool ok=true,cut=false;QTimer driver;driver.setInterval(10);QElapsedTimer elapsed;elapsed.start();
        connect(&driver,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>150000){ok=false;d->reject();return;}
            if(phase==0){auto *formatBox=d->findChild<QComboBox*>("ownedRemoteFormat");auto *approve=d->findChild<QCheckBox*>("ownedRemoteCreate");auto *go=d->findChild<QPushButton*>("ownedRemotePrepare");if(formatBox&&approve&&go){ok &= !approve->isChecked()&&!go->isEnabled();formatBox->setCurrentText(format);approve->setChecked(true);ok &= go->isEnabled();phase=1;post(go);return;}}
            if(phase==1){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->button(QMessageBox::Yes)){ok &= m->defaultButton()==m->button(QMessageBox::No);phase=2;post(m->button(QMessageBox::Yes));return;}}
            if(phase==2){auto *ws=d->findChild<QLineEdit*>("ownedRemoteWorkspace");auto *id=d->findChild<QLineEdit*>("ownedRemotePlanId");auto *review=d->findChild<QLabel*>("ownedRemoteReview");auto *consent=d->findChild<QCheckBox*>("ownedRemoteConsent");auto *go=d->findChild<QPushButton*>("ownedRemoteConfirm");if(ws&&id&&review&&consent&&go&&!ws->text().isEmpty()){
                workspace=ws->text();plan=id->text();if(!QRegularExpression("^[A-Za-z0-9]{16}$").match(workspace).hasMatch()||!QRegularExpression("^[a-f0-9]{64}$").match(plan).hasMatch()){ok=false;d->reject();return;}generated=QDir("/tmp").filePath("gitdock-owned-remote-"+workspace);source=QDir(generated).filePath("source");receiver=QDir(generated).filePath("receiver.git");
                sourceBefore=seal(source);candidate=QString::fromLatin1(sourceBefore.value(".git/refs/heads/main").trimmed());sender=d->findChild<CoreClient*>();sendingDialog=d;ok &= sender&&sender->ready()&&!sourceBefore.isEmpty()&&candidate.size()==(format=="sha1"?40:64)&&review->text().contains(candidate)&&review->text().contains(QStringLiteral("独立接收与对象完整性核验通过"))&&!QFileInfo::exists(ref())&&!sourceBefore.contains(".git/refs/remotes/owned/main")&&!sourceBefore.value("loose.txt").isEmpty()&&!consent->isChecked()&&!go->isEnabled();
                if(ok)ok &= captureCommonFixture(d,"GD-224-generated-local-first-publish-review");consent->setChecked(true);ok &= go->isEnabled();phase=3;post(go);return;}}
            if(phase==3){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->button(QMessageBox::Yes)){
                // Inject receipt loss only in this test's disposable dialog:
                // no response may reach its handler after the one approved
                // confirmation, but its real core and native CAS still run.
                if(!sender||!sendingDialog||!QObject::disconnect(sender.data(),&CoreClient::response,sendingDialog.data(),nullptr)){ok=false;m->reject();return;}ok &= m->defaultButton()==m->button(QMessageBox::No);phase=4;post(m->button(QMessageBox::Yes));return;}}
            if(phase==4&&bytes(ref()).trimmed()==candidate.toLatin1()){
                if(!sender){ok=false;d->reject();return;}cut=true;phase=5;sender->process_.kill();return;
            }
            if(phase==5){auto *status=d->findChild<QLabel*>("ownedRemoteStatus");auto *go=d->findChild<QPushButton*>("ownedRemoteConfirm");if(status&&go&&status->text().contains(QStringLiteral("不自动重放"))&&!sender->ready()){
                receiverAfter=seal(receiver);receiverIdentity=refId();ok &= cut&&!receiverAfter.isEmpty()&&receiverIdentity[1]!=0&&!go->isEnabled()&&seal(source)==sourceBefore&&bytes(ref()).trimmed()==candidate.toLatin1();
                if(ok)ok &= captureCommonFixture(d,"GD-226-actual-lost-receipt");phase=6;d->reject();return;}}
        });driver.start();entry->click();driver.stop();QCOMPARE(phase,6);QVERIFY(ok&&cut);QCOMPARE(seal(source),sourceBefore);QCOMPARE(seal(receiver),receiverAfter);QVERIFY(refId()==receiverIdentity);
        auto selectedRecord=[&]{TaskAudit::OwnedRemoteRecord selected;for(const auto &r:w.core_.taskAudit().ownedRemoteRecords())if(r.workspace==workspace&&r.plan==plan)selected=r;return selected;};
        {auto r=selectedRecord();QCOMPARE(r.candidate,candidate);QVERIFY(!r.verified&&r.task==0);}
        // Start from the actual UI's retained unresolved task, not a second
        // send button or a fabricated status/receiver response.
        phase=10;elapsed.restart();QTimer recovery;recovery.setInterval(10);connect(&recovery,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>150000){ok=false;d->reject();return;}
            if(phase==10){if(auto *go=d->findChild<QPushButton*>("ownedRemoteAuditEntry")){phase=11;post(go);return;}}
            if(phase==11){auto *table=d->findChild<QTableWidget*>("ownedRemoteAuditTable");auto *detail=d->findChild<QLabel*>("ownedRemoteAuditDetail");auto *go=d->findChild<QPushButton*>("ownedRemoteAuditRecheck");if(table&&detail&&go){int row=-1;for(int i=0;i<table->rowCount();++i)if(table->item(i,0)&&table->item(i,0)->text()==workspace){if(row!=-1){ok=false;d->reject();return;}row=i;}if(row<0){ok=false;d->reject();return;}table->selectRow(row);ok &= go->isEnabled()&&table->item(row,1)->text().contains(QStringLiteral("未返回回执"))&&detail->text().contains(candidate)&&detail->text().contains(plan)&&detail->text().contains(QStringLiteral("确认结果未知"));if(ok)ok &= captureCommonFixture(d,"GD-231-actual-unreceived-task-record");phase=12;post(go);return;}}
            if(phase==12){auto *ws=d->findChild<QLineEdit*>("ownedRemoteWorkspace");auto *id=d->findChild<QLineEdit*>("ownedRemotePlanId");auto *go=d->findChild<QPushButton*>("ownedRemoteResultQuery");auto *send=d->findChild<QPushButton*>("ownedRemoteConfirm");if(ws&&id&&go&&send){ok &= ws->text()==workspace&&id->text()==plan&&go->isEnabled()&&!send->isVisible()&&!send->isEnabled();phase=13;post(go);return;}}
            if(phase==13||phase==14){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->button(QMessageBox::Yes)){ok &= m->defaultButton()==m->button(QMessageBox::No);++phase;post(m->button(QMessageBox::Yes));return;}}
            if(phase==15){auto *status=d->findChild<QLabel*>("ownedRemoteStatus");auto *go=d->findChild<QPushButton*>("ownedRemoteRecover");if(status&&go&&status->text().contains(QStringLiteral("目标实际指向期望提交"))){ok &= status->text().count(candidate)>=2&&status->text().contains(QStringLiteral("未联网、未写入远端、未重放"))&&go->isEnabled()&&seal(receiver)==receiverAfter&&refId()==receiverIdentity&&seal(source)==sourceBefore;if(ok)ok &= captureCommonFixture(d,"GD-226-actual-matched-readback");phase=16;post(go);return;}}
            if(phase==16){auto *status=d->findChild<QLabel*>("ownedRemoteStatus");if(status&&status->text().contains(QStringLiteral("实际生成裸库对象与目标引用已核验"))){ok &= status->text().contains(candidate)&&status->text().contains(QStringLiteral("未设置上游"))&&seal(receiver)==receiverAfter&&refId()==receiverIdentity&&seal(source)==sourceBefore;phase=17;d->reject();return;}}
            if(phase==17&&d->findChild<QPushButton*>("ownedRemoteAuditEntry")){phase=18;d->reject();return;}
        });recovery.start();auditEntry->click();recovery.stop();QCOMPARE(phase,18);QVERIFY(ok);{auto r=selectedRecord();QVERIFY(r.verified&&r.task>0);QCOMPARE(r.observed,candidate);}
        // Separate actual generated-source configuration transaction: the
        // remote is already verified, never re-send it. This is deliberately
        // not a general production network or arbitrary repository profile.
        phase=20;elapsed.restart();QTimer upstream;upstream.setInterval(10);connect(&upstream,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(elapsed.elapsed()>150000){ok=false;d->reject();return;}
            if(phase==20){auto *ws=d->findChild<QLineEdit*>("ownedUpstreamWorkspace");auto *id=d->findChild<QLineEdit*>("ownedUpstreamRemoteId");auto *check=d->findChild<QCheckBox*>("ownedUpstreamReviewConsent");auto *go=d->findChild<QPushButton*>("ownedUpstreamPrepare");if(ws&&id&&check&&go){ok &= !check->isChecked()&&!go->isEnabled();ws->setText(workspace);id->setText(plan);check->setChecked(true);ok &= go->isEnabled();phase=21;post(go);return;}}
            if(phase==21||phase==23){if(auto *m=qobject_cast<QMessageBox*>(d);m&&m->button(QMessageBox::Yes)){ok &= m->defaultButton()==m->button(QMessageBox::No);++phase;post(m->button(QMessageBox::Yes));return;}}
            if(phase==22){auto *id=d->findChild<QLineEdit*>("ownedUpstreamPlanId");auto *review=d->findChild<QLabel*>("ownedUpstreamReview");auto *check=d->findChild<QCheckBox*>("ownedUpstreamConsent");auto *go=d->findChild<QPushButton*>("ownedUpstreamConfirm");if(id&&review&&check&&go&&!id->text().isEmpty()){ok &= review->text().contains(candidate)&&review->text().contains("refs/remotes/owned/main")&&review->text().contains(QStringLiteral("已持久保存确切旧配置"))&&!check->isChecked()&&!go->isEnabled()&&seal(source)==sourceBefore&&seal(receiver)==receiverAfter&&refId()==receiverIdentity;if(ok)ok &= captureCommonFixture(d,"GD-227-actual-separate-upstream-plan");check->setChecked(true);ok &= go->isEnabled();phase=23;post(go);return;}}
            if(phase==24){auto *status=d->findChild<QLabel*>("ownedUpstreamStatus");if(status&&status->text().contains(QStringLiteral("已实际核验本地上游绑定"))){auto current=seal(source);auto previous=sourceBefore;const auto tracking=current.take(".git/refs/remotes/owned/main");const auto newConfig=current.take(".git/config");const auto oldConfig=previous.take(".git/config");ok &= status->text().contains(QStringLiteral("领先 0 / 落后 0"))&&tracking.trimmed()==candidate.toLatin1()&&newConfig!=oldConfig&&current==previous&&seal(receiver)==receiverAfter&&refId()==receiverIdentity&&nativeSource({"rev-parse","--symbolic-full-name","@{u}"})==QByteArray("refs/remotes/owned/main\n")&&nativeSource({"rev-list","--left-right","--count","HEAD...@{u}"})==QByteArray("0\t0\n");if(ok)ok &= captureCommonFixture(d,"GD-228-actual-verified-zero-divergence");phase=25;d->reject();return;}}
        });upstream.start();upstreamEntry->click();upstream.stop();QCOMPARE(phase,25);QVERIFY(ok);QVERIFY(refId()==receiverIdentity);QCOMPARE(seal(receiver),receiverAfter);QCOMPARE(bytes(QDir(source).filePath("loose.txt")),sourceBefore.value("loose.txt"));QCOMPARE(bytes(QDir(source).filePath(".git/index")),sourceBefore.value(".git/index"));QCOMPARE(bytes(QDir(source).filePath(".git/refs/heads/main")),sourceBefore.value(".git/refs/heads/main"));QVERIFY(selectedRecord().verified);
#endif
    }

    void ownedRemoteDialogGatesTransferAndAllowsOnlyRestartReadback(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;
        auto *entry=window.findChild<QPushButton*>("ownedRemoteEntry");QVERIFY(entry);
        const bool pinned=qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST");
        int step=0;bool done=false,recovered=false,denied=false,upstreamDone=false,upstreamRecovered=false;QString workspaceId,planId,upstreamId;
        QTimer driver;driver.setInterval(30);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *box=qobject_cast<QMessageBox*>(d)){
                if((step==1||step==3||step==6||step==10||step==12||step==15)&&box->button(QMessageBox::Yes)){
                    ++step;QTimer::singleShot(0,box->button(QMessageBox::Yes),&QAbstractButton::click);
                }return;
            }
            if(d->windowTitle()==QStringLiteral("应用自有本地跟踪 · 独立配置与核验")){
                auto *ws=d->findChild<QLineEdit*>("ownedUpstreamWorkspace");auto *base=d->findChild<QLineEdit*>("ownedUpstreamRemoteId");auto *up=d->findChild<QLineEdit*>("ownedUpstreamPlanId");
                auto *status=d->findChild<QLabel*>("ownedUpstreamStatus");if(!ws||!base||!up||!status){d->reject();return;}
                if(step==9){
                    ws->setText(workspaceId);base->setText(planId);auto *consent=d->findChild<QCheckBox*>("ownedUpstreamReviewConsent");auto *prepare=d->findChild<QPushButton*>("ownedUpstreamPrepare");
                    if(!consent||!prepare){d->reject();return;}consent->setChecked(true);step=10;QTimer::singleShot(0,prepare,&QPushButton::click);
                }else if(step==11&&!up->text().isEmpty()){
                    upstreamId=up->text();auto *consent=d->findChild<QCheckBox*>("ownedUpstreamConsent");auto *confirm=d->findChild<QPushButton*>("ownedUpstreamConfirm");
                    if(!consent||!confirm){d->reject();return;}consent->setChecked(true);step=12;QTimer::singleShot(0,confirm,&QPushButton::click);
                }else if(step==13&&status->text().contains(QStringLiteral("已实际核验本地上游绑定"))){upstreamDone=true;step=14;d->reject();}
                else if(step==14){
                    ws->setText(workspaceId);base->setText(planId);up->setText(upstreamId);auto *recover=d->findChild<QPushButton*>("ownedUpstreamRecover");
                    if(!recover||!recover->isEnabled()){d->reject();return;}step=15;QTimer::singleShot(0,recover,&QPushButton::click);
                }else if(step==16&&status->text().contains(QStringLiteral("已实际核验本地上游绑定"))){upstreamRecovered=true;step=17;d->reject();}
                return;
            }
            if(d->windowTitle()!=QStringLiteral("应用自有本地远端 · 转移与核验"))return;
            auto *workspace=d->findChild<QLineEdit*>("ownedRemoteWorkspace");auto *plan=d->findChild<QLineEdit*>("ownedRemotePlanId");auto *status=d->findChild<QLabel*>("ownedRemoteStatus");
            if(!workspace||!plan||!status){d->reject();return;}
            if(step==0){
                auto *create=d->findChild<QCheckBox*>("ownedRemoteCreate");auto *prepare=d->findChild<QPushButton*>("ownedRemotePrepare");if(!create||!prepare){d->reject();return;}
                create->setChecked(true);step=1;QTimer::singleShot(0,prepare,&QPushButton::click);
            }else if(step==2){
                if(workspace->text().isEmpty()){
                    if(status->text().contains(QStringLiteral("未通过当前安装登记"))){denied=true;step=8;d->reject();}
                    return;
                }
                workspaceId=workspace->text();planId=plan->text();auto *consent=d->findChild<QCheckBox*>("ownedRemoteConsent");auto *confirm=d->findChild<QPushButton*>("ownedRemoteConfirm");
                if(!consent||!confirm){d->reject();return;}
                consent->setChecked(true);step=3;QTimer::singleShot(0,confirm,&QPushButton::click);
            }else if(step==4&&status->text().contains(QStringLiteral("实际生成裸库对象与目标引用已核验"))){done=true;step=5;d->reject();}
            else if(step==5){
                workspace->setText(workspaceId);plan->setText(planId);auto *recover=d->findChild<QPushButton*>("ownedRemoteRecover");if(!recover||!recover->isEnabled()){d->reject();return;}
                step=6;QTimer::singleShot(0,recover,&QPushButton::click);
            }else if(step==7&&status->text().contains(QStringLiteral("实际生成裸库对象与目标引用已核验"))){recovered=true;step=8;d->reject();}
        });
        QTimer watchdog;watchdog.setSingleShot(false);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});watchdog.start(150000);
        const auto initialId=window.id_;driver.start();entry->click();
        if(done){QCOMPARE(step,5);watchdog.start(150000);entry->click();}
        if(done&&recovered){
            auto *upstream=window.findChild<QPushButton*>("ownedUpstreamEntry");QVERIFY(upstream);step=9;watchdog.start(150000);upstream->click();
            if(upstreamDone){QCOMPARE(step,14);watchdog.start(150000);upstream->click();}
        }
        driver.stop();watchdog.stop();QCOMPARE(window.id_,initialId);
        // Cleanup only the generated opaque fixture returned by this dialog.
        if(workspaceId.size()==16&&workspaceId.toLatin1().toStdString().find_first_not_of("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz")==std::string::npos){
            QDir root(QDir("/tmp").filePath("gitdock-owned-remote-"+workspaceId));if(root.exists("enrollment")&&QFileInfo(root.path()).isDir()&&!QFileInfo(root.path()).isSymLink())root.removeRecursively();
        }
        if(pinned)QVERIFY(done&&recovered&&upstreamDone&&upstreamRecovered&&!denied);else QVERIFY((done&&recovered&&upstreamDone&&upstreamRecovered)||denied);
        const auto history=window.core_.taskAudit().ownedRemoteRecords();
        if(done){QCOMPARE(history.size(),1);QVERIFY(history[0].verified);QCOMPARE(history[0].workspace,workspaceId);QCOMPARE(history[0].plan,planId);}
        else QVERIFY(history.isEmpty());

    }

    void responsiveHeaderKeepsActualProjectAndLongBranchAccessible(){
        struct Restore{QFont font=qApp->font();QString css=qApp->styleSheet();~Restore(){qApp->setFont(font);qApp->setStyleSheet(css);}} restore;
        applyGitDockTheme(*qApp);
        const QString branch="feature/long-identity-" + QString(72,QLatin1Char('x'))+"-tail";
        QVERIFY(git({"switch","-q","-c",branch}));
        MainWindow w;w.resize(1100,650);w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        auto *bar=w.findChild<QWidget*>("toolbar"),*identity=w.findChild<QWidget*>("toolbarIdentity"),*actions=w.findChild<QWidget*>("toolbarActions");
        auto *brand=w.findChild<QLabel*>("brand"),*project=w.findChild<QLabel*>("toolbarRepository"),*ref=w.findChild<QLabel*>("toolbarBranch");
        auto *open=w.findChild<QPushButton*>("toolbarOpenRepository"),*command=w.findChild<QPushButton*>("commandCenter");
        QVERIFY(bar&&identity&&actions&&brand&&project&&ref&&open&&command);
        QCOMPARE(project->text(),QFileInfo(root_).fileName());QCOMPARE(ref->text(),branch);
        QCOMPARE(project->accessibleDescription(),QString::fromStdString(w.repo_.root()));
        QCOMPARE(ref->accessibleDescription(),"refs/heads/"+branch);
        QVERIFY(project->accessibleName().contains(project->text())&&ref->accessibleName().contains(branch));
        QVERIFY(project->toolTip().contains(project->text().toHtmlEscaped())&&ref->toolTip().contains(("refs/heads/"+branch).toHtmlEscaped()));
        const auto buttons=bar->findChildren<QPushButton*>();QCOMPARE(buttons.size(),9);
        for(auto *b:{open,w.refresh_,w.fetchReview_,w.pullReview_,w.pushReview_,w.topStash_,w.topMerge_,command,w.cancel_})QVERIFY(buttons.contains(b));
        auto geometry=[&]{
            if(brand->width()<brand->fontMetrics().horizontalAdvance(brand->text())||project->width()<104||ref->width()<70)return false;
            for(auto *widget:QList<QWidget*>{brand,project,ref,open,w.refresh_,w.fetchReview_,w.pullReview_,w.pushReview_,w.topStash_,w.topMerge_,command,w.cancel_}){
                const QRect placed(widget->mapTo(bar,QPoint()),widget->size());
                if(!widget->isVisible()||!bar->rect().contains(placed))return false;
            }
            for(auto *b:buttons)if(b->width()<b->minimumSizeHint().width()||b->height()<b->minimumSizeHint().height())return false;
            return true;
        };
        QTRY_VERIFY_WITH_TIMEOUT(geometry(),5000);QCOMPARE(w.size(),QSize(1100,650));
        QVERIFY(ref->fontMetrics().horizontalAdvance(ref->text())>ref->width()); // intentional paint-only middle elision
        auto *copyProject=project->findChild<QAction*>("headerCopyExact"),*copyRef=ref->findChild<QAction*>("headerCopyExact");
        QVERIFY(copyProject&&copyRef&&copyProject->isEnabled()&&copyRef->isEnabled());
        const auto request=w.id_;const auto tree=w.repo_.tree_id();
        QApplication::clipboard()->setText("fixture-copy-sentinel");copyProject->trigger();
        QCOMPARE(QApplication::clipboard()->text(),QString::fromStdString(w.repo_.root()));
        copyRef->trigger();QCOMPARE(QApplication::clipboard()->text(),"refs/heads/"+branch);
        QCOMPARE(w.id_,request);QCOMPARE(w.repo_.tree_id(),tree);QVERIFY(!w.active_);
        w.resize(1600,900);QTRY_VERIFY_WITH_TIMEOUT(geometry()&&!bar->property("stacked").toBool(),5000);QCOMPARE(w.size(),QSize(1600,900));
        w.resize(1100,650);QTRY_VERIFY_WITH_TIMEOUT(geometry(),5000);QCOMPARE(w.size(),QSize(1100,650));
        QCOMPARE(w.repoName_->text(),project->text());QCOMPARE(w.branchName_->text(),branch);
        // A source session failure clears previous protected identity tooltips
        // and copy values; it must not display a stale path or branch.
        w.offline(QStringLiteral("fixture offline"));
        QCOMPARE(project->text(),QStringLiteral("核心离线"));QCOMPARE(ref->text(),QStringLiteral("—"));
        QVERIFY(!copyProject->isEnabled()&&!copyRef->isEnabled()&&!project->toolTip().contains(root_)&&!ref->toolTip().contains(branch));
    }

    void historyGraphAndWorkspaceRetainRealControlsAtNarrowSize(){
        struct Restore{QFont font=qApp->font();QString css=qApp->styleSheet();~Restore(){qApp->setFont(font);qApp->setStyleSheet(css);}} restore;
        applyGitDockTheme(*qApp);
        MainWindow window;window.resize(1100,650);window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QCOMPARE(window.size(),QSize(1100,650));QVERIFY(window.model_.rowCount()>0);
        const auto labels=window.model_.index(0,1).data(HistoryModel::BranchLabelsRole).toStringList();QVERIFY(labels.contains("main"));
        QVERIFY(window.history_->viewport()->height()>=220);
        auto *tools=window.findChild<QScrollArea*>("historyAnalysisScroll");QVERIFY(tools);
        tools->ensureWidgetVisible(window.rangeContributors_,0,0);
        QTRY_VERIFY(tools->viewport()->rect().contains(window.rangeContributors_->mapTo(tools->viewport(),window.rangeContributors_->rect().center())));
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.files_->rowCount()>0);
        const auto before=read(".git/index"),work=read("focus.txt");
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QCOMPARE(window.pages_->currentWidget(),window.workspacePage_);QVERIFY(window.findChild<QWidget*>("workspaceOverviewSplit"));
        window.stagedFiles_->setCurrentCell(0,0);window.stagedFiles_->selectRow(0);
        QCOMPARE(window.workspaceSelectionPath_->text(),window.stagedFiles_->item(0,0)->text());QVERIFY(window.stagedPreviewOpen_->isEnabled());
        QCOMPARE(window.size(),QSize(1100,650));
        window.stagedPreviewOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QCOMPARE(window.pages_->currentWidget(),window.previewPage_);QVERIFY(window.previewModel_.loaded()>0);
        window.previewBack_->click();QCOMPARE(window.pages_->currentWidget(),window.workspacePage_);
        window.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QCOMPARE(window.pages_->currentWidget(),window.worktreePage_);QVERIFY(window.worktreePane_->findChild<QWidget*>("worktreeVisualSplit"));
        auto *inventory=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");QVERIFY(inventory&&inventory->model()->rowCount()>0);
        QCOMPARE(window.size(),QSize(1100,650));QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
    }

    void versionDiffModesAndMetadataKeepActualSelectedObjects_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void versionDiffModesAndMetadataKeepActualSelectedObjects(){
        QFETCH(QString,format);
        const QByteArray textOld("line one\nchange old\nline three\nline four\nline five\nline six\nline seven\nline eight\nwhite-anchor  \nline ten\n");
        const QByteArray textNew("line one\nchange new\nline three\nline four\nline five\nline six\nline seven\nline eight\nwhite-anchor \nline ten\n");
        const QByteArray binaryOld("old\0binary",10),binaryNew("new\0binary-data",15);
        const QByteArray largeOld=QByteArray("old large row\n").repeated(340000);QByteArray largeNew=largeOld;largeNew.replace(0,3,"new");
        QVERIFY(largeOld.size()>4*1024*1024);
        QVERIFY(write("layout.txt",textOld,true));QVERIFY(write("binary.bin",binaryOld,true));QVERIFY(write("large.txt",largeOld,true));QVERIFY(git({"add","--","layout.txt","binary.bin","large.txt"}));QVERIFY(git({"commit","-qm","version diff old"}));
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(write("layout.txt",textNew));QVERIFY(write("binary.bin",binaryNew));QVERIFY(git({"add","--","layout.txt","binary.bin"}));QVERIFY(git({"commit","-qm","version diff new"}));
        const auto target=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        // Separate comparison for the oversized blob: the core deliberately
        // withholds all numstat results if any compared blob exceeds budget.
        QVERIFY(write("large.txt",largeNew));QVERIFY(git({"add","--","large.txt"}));QVERIFY(git({"commit","-qm","version diff large"}));
        const auto tip=read(".git/refs/heads/main");const auto latest=QString::fromUtf8(tip).trimmed();
        const auto head=read(".git/HEAD"),index=read(".git/index"),config=read(".git/config"),log=read(".git/logs/HEAD"),work=read("focus.txt");
        auto oid=[&](const QByteArray &bytes){QByteArray raw="blob "+QByteArray::number(bytes.size());raw.append('\0');raw.append(bytes);return QString::fromLatin1(QCryptographicHash::hash(raw,format=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex());};
        MainWindow w;w.resize(1600,900);w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        QVERIFY(w.model_.rowCount()>=3&&w.model_.revision(1));QCOMPARE(QString::fromStdString(w.model_.revision(1)->oid()),target);
        w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==target,30000);QCOMPARE(w.baseOid_,base);
        int textRow=-1;for(int i=0;i<w.files_->rowCount();++i)if(w.files_->item(i,0)->text()=="layout.txt")textRow=i;
        QVERIFY(textRow>=0);QCOMPARE(w.files_->item(textRow,1)->text(),QString("2"));QCOMPARE(w.files_->item(textRow,2)->text(),QString("2"));const auto stats=QStringLiteral("%1 · +%2 −%3").arg(w.files_->item(textRow,3)->text(),w.files_->item(textRow,1)->text(),w.files_->item(textRow,2)->text());const auto summary=w.detailFileCount_->text();
        gitdock::v1::FilePreview actual;gitdock::v1::ObjectMetadata objectMeta;int metaReplies=0;
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_file_preview())actual=r.file_preview();if(r.has_object_metadata()){++metaReplies;objectMeta=r.object_metadata();}});
        w.files_->selectRow(textRow);w.previewOpen_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.previewModel_.loaded()>0,30000);QCOMPARE(w.pages_->currentWidget(),w.previewPage_);
        const auto direction=w.previewVersions_->text();QVERIFY(direction.contains(base)&&direction.contains(target));QCOMPARE(w.previewFileStats_->text(),stats);QCOMPARE(w.previewListSummary_->text(),summary);QCOMPARE(w.previewTitle_->text(),QString("layout.txt"));
        const auto path=w.previewPath_;const auto snapshot=w.previewSnapshot_;const auto requests=w.id_;const auto loaded=w.previewModel_.loaded();
        auto exactAnchor=[](const std::optional<FilePreviewModel::Anchor>&a,const std::optional<FilePreviewModel::Anchor>&b){return a&&b&&a->hunk==b->hunk&&a->ordinal==b->ordinal&&a->added==b->added;};
        auto findLine=[&](const QString &needle){for(int r=0;r<w.previewModel_.rowCount();++r)for(int c=0;c<w.previewModel_.columnCount();++c){const auto i=w.previewModel_.index(r,c);if(i.data().toString().contains(needle))return i;}return QModelIndex{};};
        const auto changed=findLine("change new");QVERIFY(changed.isValid());w.previewView_->setCurrentIndex(changed);const auto anchor=w.previewModel_.anchor(changed);QVERIFY(anchor&&anchor->added);
        QVERIFY(captureCommonFixture(&w,"GD-025-text-mode-split"));
        w.previewMode_->setCurrentIndex(1);QVERIFY(!w.previewModel_.split());QVERIFY(exactAnchor(anchor,w.previewModel_.anchor(w.previewView_->currentIndex())));QCOMPARE(w.previewPath_,path);QCOMPARE(w.previewVersions_->text(),direction);QCOMPARE(w.previewFileStats_->text(),stats);QCOMPARE(w.previewListSummary_->text(),summary);QCOMPARE(w.previewSnapshot_,snapshot);
        QVERIFY(captureCommonFixture(&w,"GD-025-text-mode-unified"));
        w.previewMode_->setCurrentIndex(0);QVERIFY(w.previewModel_.split());QVERIFY(exactAnchor(anchor,w.previewModel_.anchor(w.previewView_->currentIndex())));
        const auto whitespace=findLine("white-anchor");QVERIFY(whitespace.isValid());w.previewView_->setCurrentIndex(whitespace);const auto hidden=w.previewModel_.anchor(whitespace);QVERIFY(hidden);
        w.previewHideWhitespace_->setChecked(true);QVERIFY(!w.previewModel_.locate(*hidden).isValid());QVERIFY(!w.previewView_->currentIndex().isValid());QVERIFY(w.previewAnchorNotice_->isVisible());QVERIFY(exactAnchor(hidden,w.previewAnchor_));
        w.previewMode_->setCurrentIndex(1);QVERIFY(exactAnchor(hidden,w.previewAnchor_));QVERIFY(!w.previewView_->currentIndex().isValid());
        w.previewHideWhitespace_->setChecked(false);QVERIFY(exactAnchor(hidden,w.previewModel_.anchor(w.previewView_->currentIndex())));QVERIFY(!w.previewAnchorNotice_->isVisible());
        QCOMPARE(w.previewSnapshot_,snapshot);QCOMPARE(w.previewModel_.loaded(),loaded);QCOMPARE(w.previewPath_,path);QCOMPARE(w.previewVersions_->text(),direction);QCOMPARE(w.previewFileStats_->text(),stats);QCOMPARE(w.id_,requests);
        auto selectFile=[&](const QString &name){for(int i=0;i<w.previewFiles_->count();++i)if(w.previewFiles_->item(i)->data(Qt::UserRole+1).toString()==name){w.previewFiles_->setCurrentRow(i);return true;}return false;};
        for(bool large:{false,true}){
            const QString name=large?"large.txt":"binary.bin";const auto oldBytes=large?largeOld:binaryOld,newBytes=large?largeNew:binaryNew;
            const auto oldOid=oid(oldBytes),newOid=oid(newBytes);const int prior=metaReplies;
            if(large){
                w.previewBack_->click();QCOMPARE(w.pages_->currentWidget(),w.historyPage_);w.history_->selectRow(0);
                QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==latest,30000);QCOMPARE(w.baseOid_,target);
                int row=-1;for(int i=0;i<w.files_->rowCount();++i)if(w.files_->item(i,0)->text()==name)row=i;
                QVERIFY(row>=0);w.files_->selectRow(row);
            }
            const auto start=w.id_;
            if(large)w.previewOpen_->click();else QVERIFY(selectFile(name));
            QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.previewMetadataChange_.has_value(),30000);
            const auto metadataDirection=w.previewVersions_->text();
            if(large)QVERIFY(metadataDirection.contains(target)&&metadataDirection.contains(latest));else QCOMPARE(metadataDirection,direction);
            QCOMPARE(w.previewTitle_->text(),name);QVERIFY(w.previewMetadataPanel_->isVisible());QVERIFY(!w.previewView_->isVisible());
            QVERIFY(actual.metadata_only()&&actual.lines_size()==0&&actual.total_edits()==0&&actual.change().path_key()==name.toStdString()&&actual.change().old_oid()==oldOid.toStdString()&&actual.change().new_oid()==newOid.toStdString());
            QCOMPARE(w.previewModel_.loaded(),0);QVERIFY(!w.previewNext_->isEnabled()&&!w.previewAnchor_);QVERIFY(w.previewObjects_->text().contains(oldOid)&&w.previewObjects_->text().contains(newOid)&&w.previewObjects_->text().contains("100644"));
            QVERIFY(w.previewStatus_->text().contains(large?QStringLiteral("对象过大"):QStringLiteral("二进制")));QVERIFY(w.previewOldMetadataLoad_->isEnabled()&&w.previewNewMetadataLoad_->isEnabled());QVERIFY(w.previewOldMetadata_->text().contains(QStringLiteral("尚未核验"))&&w.previewNewMetadata_->text().contains(QStringLiteral("尚未核验")));
            QCOMPARE(metaReplies,prior);QCOMPARE(w.id_,start+1);
            w.previewOldMetadataLoad_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&metaReplies==prior+1,30000);
            QCOMPARE(QString::fromStdString(objectMeta.oid()),oldOid);QCOMPARE(QString::fromStdString(objectMeta.object_type()),QString("blob"));QCOMPARE(objectMeta.size(),quint64(oldBytes.size()));
            QVERIFY(w.previewOldMetadata_->text().contains(oldOid)&&w.previewOldMetadata_->text().contains(QString::number(oldBytes.size()))&&w.previewOldMetadata_->text().contains(QStringLiteral("正文未加载")));QVERIFY(w.previewNewMetadata_->text().contains(QStringLiteral("尚未核验")));
            w.previewNewMetadataLoad_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&metaReplies==prior+2,30000);
            QCOMPARE(QString::fromStdString(objectMeta.oid()),newOid);QCOMPARE(objectMeta.size(),quint64(newBytes.size()));QVERIFY(w.previewNewMetadata_->text().contains(newOid)&&w.previewNewMetadata_->text().contains(QString::number(newBytes.size()))&&w.previewNewMetadata_->text().contains(QStringLiteral("正文未加载")));
            QCOMPARE(w.id_,start+3);QCOMPARE(w.previewModel_.loaded(),0);QVERIFY(!w.previewNext_->isEnabled());QCOMPARE(w.previewVersions_->text(),metadataDirection);QVERIFY(captureCommonFixture(&w,large?"GD-025-large-metadata":"GD-025-binary-metadata"));
        }
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read("focus.txt"),work);QCOMPARE(read("layout.txt"),textNew);QCOMPARE(read("binary.bin"),binaryNew);QCOMPARE(read("large.txt"),largeNew);
    }

    void ownedPolicyDialogRunsOnlyExplicitGeneratedFixture(){
        MainWindow window;window.show();window.gitPath_=git_;
        auto *entry=window.findChild<QPushButton*>("ownedPolicyEntry");QVERIFY(entry);
        const bool pinned=qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST");
        int step=0;QString observed;QTimer driver;driver.setInterval(30);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto *consent=d->findChild<QCheckBox*>("ownedPolicyConsent");auto *probe=d->findChild<QPushButton*>("ownedPolicyProbe");auto *status=d->findChild<QLabel*>("ownedPolicyStatus");if(!consent||!probe||!status)return;
            if(step==0){if(probe->isEnabled()){d->reject();return;}consent->setChecked(true);if(!probe->isEnabled()){d->reject();return;}step=1;probe->click();return;}
            if(status->text().contains("真实本地接收")||status->text().contains("未取得完整实证")){observed=status->text();step=2;d->reject();}
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});
        driver.start();watchdog.start(150000);entry->click();driver.stop();watchdog.stop();QCOMPARE(step,2);
        if(pinned){QVERIFY(observed.contains("过期旧值被引用 CAS 拒绝"));QVERIFY(observed.contains("未创建"));QVERIFY(observed.contains("未知"));}
        else QVERIFY(observed.contains("未取得完整实证")||observed.contains("真实本地接收"));
    }

    void productionThemeToolWidths_data(){
        QTest::addColumn<QSize>("size");QTest::newRow("small")<<QSize(1100,650);QTest::newRow("large")<<QSize(1600,900);
    }
    void productionThemeToolWidths(){
        QFETCH(QSize,size);
        struct Restore{QFont font=qApp->font();QString css=qApp->styleSheet();~Restore(){qApp->setFont(font);qApp->setStyleSheet(css);}} restore;
        applyGitDockTheme(*qApp);
        MainWindow window;window.resize(size);window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *nav=window.findChild<QScrollArea*>("sidebarScroll"),*detail=window.findChild<QScrollArea*>("commitDetailScroll");
        QVERIFY(nav&&detail);auto *jump=window.findChild<QComboBox*>("sidebarCategoryJump");QVERIFY(jump&&jump->count()==7&&jump->isVisible());
        nav->verticalScrollBar()->setValue(0);
        auto verticallyVisible=[&](QWidget *w){const auto top=w->mapTo(nav->viewport(),w->rect().topLeft()).y(),bottom=w->mapTo(nav->viewport(),w->rect().bottomRight()).y();return top>=0&&bottom<nav->viewport()->height();};
        for(auto *primary:{window.workspaceNav_,window.historyNav_,window.reflog_,window.repoOverview_,window.worktreeList_})QVERIFY(verticallyVisible(primary));
        // Category navigation is purely scroll movement. Every existing
        // specialist button remains the same real widget, with its enabled
        // state and accessibility intact; no action is fired by jumping.
        const auto actions=nav->widget()->findChildren<QPushButton*>(QString(),Qt::FindDirectChildrenOnly);QVERIFY(actions.size()>65);
        QMap<QPushButton*,QPair<bool,bool>> states;for(auto *b:actions){states.insert(b,{b->isVisible(),b->isEnabled()});QVERIFY(!b->accessibleName().isEmpty());}
        const auto tree=window.repo_.tree_id();const auto request=window.id_;
        for(int i=1;i<jump->count();++i){jump->setCurrentIndex(i);auto *heading=nav->widget()->findChild<QLabel*>(QStringLiteral("sidebarCategoryHeading%1").arg(i));QVERIFY(heading);QTRY_VERIFY(verticallyVisible(heading));}
        for(auto *b:actions){QCOMPARE(b->isVisible(),states.value(b).first);QCOMPARE(b->isEnabled(),states.value(b).second);if(b->isVisible()){nav->ensureWidgetVisible(b,0,0);QTRY_VERIFY(verticallyVisible(b));}}
        QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(window.id_,request);QVERIFY(!window.active_);
        jump->setCurrentIndex(0);nav->ensureWidgetVisible(window.historyNav_,0,0);
        QTest::mouseClick(window.historyNav_,Qt::LeftButton);QCOMPARE(window.pages_->currentWidget(),window.historyPage_);
        const auto cell=window.history_->visualRect(window.model_.index(0,0));QVERIFY(cell.isValid());
        QTest::mouseClick(window.history_->viewport(),Qt::LeftButton,Qt::NoModifier,cell.center());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QCOMPARE(window.size(),size);
        for(auto *area:{nav,detail}){
            qInfo()<<"tool widths"<<size<<area->objectName()<<area->viewport()->width()<<area->widget()->width()
                <<"content minimum hint"<<area->widget()->minimumSizeHint().width()<<"scroll cap"<<area->maximumWidth()
                <<"vertical gutter"<<area->verticalScrollBar()->width();
            QCOMPARE(area->horizontalScrollBarPolicy(),Qt::ScrollBarAsNeeded);
            QTRY_VERIFY(area->viewport()->width()>=area->widget()->width());
        }
        if(size.width()==1100){
            // A late status label can invalidate the pre-show layout hint.
            // Exercise the actual sidebar with an unbroken, deliberately wide
            // Git version token; the bounded minimum must grow, and access
            // remains available through horizontal scrolling beyond the cap.
            const auto original=window.gitVersion_->text();
            window.gitVersion_->setText(QStringLiteral("Git"));
            QCOMPARE(nav->maximumWidth(),300);QTRY_VERIFY(nav->minimumWidth()<nav->maximumWidth());
            const int shortMinimum=nav->minimumWidth();
            window.gitVersion_->setText(QString(100,QLatin1Char('W')));
            QTRY_COMPARE(nav->minimumWidth(),nav->maximumWidth());
            QVERIFY(nav->minimumWidth()>shortMinimum);
            QTRY_VERIFY(nav->horizontalScrollBar()->maximum()>0);
            window.gitVersion_->setText(original);
            QTRY_VERIFY(nav->viewport()->width()>=nav->widget()->width());
            QCOMPARE(window.size(),size);
        }
        detail->ensureWidgetVisible(window.files_,0,0);window.files_->setFocus();QTRY_VERIFY(window.files_->hasFocus());
        detail->ensureWidgetVisible(window.revertPreview_,0,0);
        QTRY_VERIFY(detail->viewport()->rect().contains(window.revertPreview_->mapTo(detail->viewport(),window.revertPreview_->rect().topLeft())));
        QTRY_VERIFY(detail->viewport()->rect().contains(window.revertPreview_->mapTo(detail->viewport(),window.revertPreview_->rect().bottomRight())));
    }

    void smallHistoryWindowKeepsDetailToolsReachable(){
        MainWindow window;window.resize(1100,650);window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        auto *scroll=window.findChild<QScrollArea*>("commitDetailScroll");QVERIFY(scroll);
        QTRY_VERIFY(scroll->verticalScrollBar()->maximum()>0);
        QVERIFY(window.files_->height()>=140);
        scroll->ensureWidgetVisible(window.revertPreview_,0,0);
        QTRY_VERIFY(scroll->viewport()->rect().contains(window.revertPreview_->mapTo(scroll->viewport(),window.revertPreview_->rect().center())));
        scroll->ensureWidgetVisible(window.previewOpen_,0,0);
        QTRY_VERIFY(scroll->viewport()->rect().contains(window.previewOpen_->mapTo(scroll->viewport(),window.previewOpen_->rect().center())));
        QVERIFY(window.width()<1300);QVERIFY(window.height()<800);
    }

    void bisectDraftSkipAmbiguousResumeAndFinish(){
        QVERIFY(git({"commit","--allow-empty","-qm","middle"}));QVERIFY(git({"commit","--allow-empty","-qm","bad"}));
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto click=[&](const QString&name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("二分定位：选择边界")){for(auto *c:d->findChildren<QComboBox*>())c->setCurrentIndex(c->accessibleName()==QStringLiteral("已知正常提交")?2:0);++stage;click("计算候选提交");}
            else if(stage==1&&d->windowTitle()==QStringLiteral("二分定位草稿（只读）")){++stage;click("跳过候选");}
            else if((stage==2||stage==3)&&d->windowTitle()==QStringLiteral("二分定位草稿（只读）")){bool ambiguous=false;for(auto *l:d->findChildren<QLabel*>())ambiguous|=l->text().contains(QStringLiteral("无法唯一定位"));if(!ambiguous)return;++stage;if(stage==3)d->reject();else click("结束草稿");}
        });timer.start();w.bisectDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!w.active_,30000);w.bisectDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();
        QVERIFY(w.bisectSessions_.isEmpty());QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/BISECT_START")));
    }
    void bisectDraftNarrowsLinearRangeAndOpensDetail() {
        for(int i=1;i<7;++i)QVERIFY(git({"commit","-qm","version "+QString::number(i),"--allow-empty"}));
        auto before=read(".git/index"),head=read(".git/refs/heads/main"),work=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QCOMPARE(window.model_.rowCount(),7);
        int step=0;bool boundaryObserved=false,captured=false;QTimer driver;driver.setInterval(10);
        connect(&driver,&QTimer::timeout,&window,[&]{
            auto *dlg=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dlg)return;
            auto *buttons=dlg->findChild<QDialogButtonBox*>();if(!buttons){dlg->reject();return;}
            if(step==0){
                auto combos=dlg->findChildren<QComboBox*>();if(combos.size()!=2){dlg->reject();return;}
                for(auto *combo:combos)combo->setCurrentIndex(combo->accessibleName()==QStringLiteral("已知正常提交")?6:0);
                auto *good=dlg->findChild<QComboBox*>("bisectGood");auto *bad=dlg->findChild<QComboBox*>("bisectBad");auto *args=dlg->findChild<QLabel*>("bisectCommandPreview");auto *start=dlg->findChild<QPushButton*>("bisectStartBlocked");auto *copy=dlg->findChild<QPushButton*>("bisectCopyCommand");
                if(good&&bad&&args&&start&&copy){copy->click();auto *commandScroll=dlg->findChild<QScrollArea*>("bisectCommandPreviewScroll");boundaryObserved=commandScroll&&commandScroll->widget()==args&&!start->isEnabled()&&buttons->isAncestorOf(start)&&start->isVisible()&&start->visibleRegion().boundingRect().height()>=start->height()-2&&args->property("commandPreview").toBool()&&args->textInteractionFlags().testFlag(Qt::TextSelectableByMouse)&&args->text()==QStringLiteral("git bisect start %1 %2").arg(bad->currentData().toString(),good->currentData().toString())&&QApplication::clipboard()->text()==args->text();if(boundaryObserved)captured=captureCommonFixture(dlg,"GD-008");}
            }
            for(auto *button:buttons->buttons()){
                if((step==0&&button->text()==QStringLiteral("计算候选提交"))||
                   (step==1&&button->text()==QStringLiteral("已验证异常"))||
                   (step==2&&button->text()==QStringLiteral("查看候选提交详情"))){++step;button->click();return;}
            }
            dlg->reject();
        });
        driver.start();window.bisectDraft_->click();
        QTRY_VERIFY_WITH_TIMEOUT(step==3&&!window.active_&&!window.listedDetailOid_.isEmpty(),30000);driver.stop();
        QVERIFY(boundaryObserved&&captured);QCOMPARE(window.listedDetailOid_,window.detailOid_);QCOMPARE(window.model_.rowCount(),7);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read("focus.txt"),work);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/BISECT_START")));
    }

    void bisectDirtyStartRetainsBoundsAndShowsObservedBlockers_data(){QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);}
    void bisectDirtyStartRetainsBoundsAndShowsObservedBlockers(){
        QFETCH(QString,format);
        const auto goodId=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"commit","--allow-empty","-qm","middle"}));QVERIFY(git({"commit","--allow-empty","-qm","bad"}));
        const auto badId=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(write("focus.txt","actual staged blocker\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","actual live blocker\n"));QVERIFY(write("untracked.txt","not saved\n"));
        const auto index=read(".git/index"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),log=read(".git/logs/HEAD"),config=read(".git/config"),live=read("focus.txt"),untracked=read("untracked.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        gitdock::v1::BisectDraft observed;int receipts=0;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_bisect_draft()){observed=r.bisect_draft();++receipts;}});
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        const auto requestBase=w.id_;int phase=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString&why){guard.fail(w,phase,why);};
            auto *good=d->findChild<QComboBox*>("bisectGood"),*bad=d->findChild<QComboBox*>("bisectBad");
            auto *start=d->findChild<QPushButton*>("bisectStartBlocked"),*review=d->findChild<QPushButton*>("bisectReviewFiles"),*copy=d->findChild<QPushButton*>("bisectCopyCommand");
            auto *state=d->findChild<QLabel*>("bisectProtectionState"),*args=d->findChild<QLabel*>("bisectCommandPreview");auto *table=d->findChild<QTableWidget*>("bisectBlockingFiles");
            if(!good||!bad||!start||!review||!copy||!state||!args||!table||start->isEnabled()){fail("actual GD008 boundary protection controls");return;}
            if(phase==0){const int g=good->findData(goodId),b=bad->findData(badId);if(g<0||b<0){fail("exact boundary absent");return;}good->setCurrentIndex(g);bad->setCurrentIndex(b);
                if(table->isVisible()||!review->isEnabled()||w.id_!=requestBase){fail("unrequested scan or initial scope was not unknown");return;}
                phase=1;guard.post(w,phase,review,"click");return;}
            const bool exact=good->currentData().toString()==goodId&&bad->currentData().toString()==badId;
            if(!exact){fail("selected good/bad changed");return;}
            if(phase==1){
                if(receipts!=1||!observed.explicitly_review_save_scope()||observed.tree_id()!=w.repo_.tree_id()||QString::fromStdString(observed.good_oid())!=goodId||QString::fromStdString(observed.bad_oid())!=badId||!observed.has_observed_staged_blockers()||observed.observed_staged_blockers().files_size()!=1||observed.observed_staged_blockers().files(0).path_key()!="focus.txt"||!table->isVisible()||!state->text().contains(QStringLiteral("停在起点"))){fail("actual typed blocked start/index scope mismatch");return;}
                bool staged=false,rawUntracked=false;for(int i=0;i<table->rowCount();++i){auto *path=table->item(i,0);auto *reason=table->item(i,1);
                    if(path->data(Qt::UserRole).toByteArray()=="focus.txt")staged=reason->text().contains(QStringLiteral("已暂存"));
                    if(path->data(Qt::UserRole).toByteArray()=="untracked.txt")rawUntracked=reason->text().contains(QStringLiteral("未跟踪"));}
                if(!staged||(observed.has_observed_raw_blockers()?(!rawUntracked||!observed.observed_raw_blockers().independently_rechecked()):!state->text().contains(QStringLiteral("仍未知")))){fail("actual blocking file or explicit unknown live scope missing");return;}
                copy->click();if(QApplication::clipboard()->text()!=QStringLiteral("git bisect start %1 %2").arg(badId,goodId)||w.id_!=requestBase+1||!w.bisectSessions_.isEmpty()){fail("copy/start changed session or exact parameters");return;}
                if(!guard.capture(w,phase,d,"GD-008-dirty-blocked-start"))return;
                // Leaving the blocked dialog retains exact boundaries but not
                // a potentially stale worktree proof.
                phase=2;guard.post(w,phase,d,"reject");return;
            }
            if(phase==2){if(table->isVisible()||!state->text().contains(QStringLiteral("尚未核验"))||w.id_!=requestBase+1){fail("stale blocker proof reused");return;}phase=3;guard.post(w,phase,d,"reject");return;}
            fail("unexpected GD008 boundary review");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.bisectDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(postModal(w.bisectDraft_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),10000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(guard.captures==QSet<QString>({"GD-008-dirty-blocked-start"}));QVERIFY(w.bisectSessions_.isEmpty());QCOMPARE(w.id_,requestBase+1);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),live);QCOMPARE(read("untracked.txt"),untracked);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/BISECT_START")));QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/stash")));
    }

    void leavingHistoryBeforeReadOnlyResultDoesNotDisconnect(){
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *recent=static_cast<QPushButton*>(nullptr);
        for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){recent=b;break;}
        QVERIFY(recent);const auto tree=window.repo_.tree_id();
        for(auto *action:{window.localConfig_,window.remoteConfig_,window.contributors_,window.version_,window.signature_}){
            window.historyNav_->click();
            if(action==window.version_||action==window.signature_){
                window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
            }
            QVERIFY(action->isEnabled());action->click();
            QVERIFY(window.active_);recent->click();
            QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
            QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
            QVERIFY2(window.hasRepo_&&window.handshaken_,"valid delayed result incorrectly disconnected repository");
            QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
        }
        window.historyNav_->click();QVERIFY(window.hasRepo_&&window.historyNav_->isEnabled());
        QTimer::singleShot(0,&window,[&]{
            auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
            if(input){input->setTextValue("refs/heads/main");input->accept();}
        });
        window.exactRefs_->click();QVERIFY(window.active_);recent->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QVERIFY(window.hasRepo_&&window.handshaken_);
        QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
    }

    void delayedDraftAndObjectQueriesRespectNavigationCancelAndRepositorySwitch(){
        using namespace gitdock::v1;
        QVERIFY(git({"commit","-qm","second"}));QVERIFY(git({"branch","base","HEAD~1"}));
        const auto index=read(".git/index");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QVERIFY(window.model_.rowCount()==2);const auto tree=window.repo_.tree_id(),head=window.repo_.head_oid();
        const auto base=window.model_.revision(1)->oid();
        QPushButton *recent=nullptr;
        for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){recent=b;break;}
        QVERIFY(recent);bool popup=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){popup=true;d->reject();}});
        timer.start();Response observed;
        connect(&window.core_,&CoreClient::response,&window,[&](const Response &r){if(!r.has_cancel())observed=r;});
        using Kind=MainWindow::Kind;
        auto leave=[&](Kind kind,Request req,Response::ResultCase expected){
            window.historyNav_->click();observed.Clear();popup=false;window.queue({kind,std::move(req)});
            const auto id=window.active_->request.request_id();recent->click();
            QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&observed.request_id()==id,30000);
            QCOMPARE(observed.result_case(),expected);
            QVERIFY(window.hasRepo_&&window.handshaken_&&!popup);QCOMPARE(window.repo_.tree_id(),tree);
            QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
        };
        {
            Request r;auto *q=r.mutable_bisect_draft();q->set_tree_id(tree);q->set_good_oid(base);q->set_bad_oid(head);
            leave(Kind::BisectDraft,std::move(r),Response::kBisectDraft);
        }
        {
            Request r;auto *q=r.mutable_commit_ancestors();q->set_tree_id(tree);q->set_left_oid(base);q->set_right_oid(head);
            leave(Kind::CommitAncestors,std::move(r),Response::kCommitAncestors);
        }
        {
            QVERIFY(git({"update-ref","refs/remotes/origin/fixture","HEAD"}));
            Request r;auto *q=r.mutable_tracking_draft();q->set_tree_id(tree);q->set_local_oid(head);q->set_remote_ref("refs/remotes/origin/fixture");
            leave(Kind::TrackingDraft,std::move(r),Response::kTrackingDraft);
        }
        RebasePlan plan;
        {
            Request r;auto *q=r.mutable_rebase_plan();q->set_tree_id(tree);q->set_target_oid(base);q->set_source_oid(head);
            leave(Kind::RebasePlan,std::move(r),Response::kRebasePlan);plan=observed.rebase_plan();
        }
        {
            Request r;auto *q=r.mutable_rebase_review();q->set_tree_id(tree);q->set_plan_digest(plan.digest());
            for(const auto &entry:plan.commits()){auto *step=q->add_steps();step->set_oid(entry.oid());step->set_action(REBASE_ACTION_PICK);}
            leave(Kind::RebaseReview,std::move(r),Response::kRebaseReview);
        }
        {
            Request r;auto *q=r.mutable_patch_identity();q->set_tree_id(tree);q->set_oid(head);
            leave(Kind::PatchIdentity,std::move(r),Response::kPatchIdentity);
        }
        {
            Request r;auto *q=r.mutable_patch_equivalence();q->set_tree_id(tree);q->set_left_oid(head);q->set_right_oid(head);
            leave(Kind::PatchEquivalence,std::move(r),Response::kPatchEquivalence);
        }
        {
            Request r;auto *q=r.mutable_patch_range();q->set_tree_id(tree);q->set_left_base(base);q->set_left_tip(head);q->set_right_base(base);q->set_right_tip(head);
            leave(Kind::PatchRange,std::move(r),Response::kPatchRange);
        }
        {
            Request r;auto *q=r.mutable_reset_risk();q->set_tree_id(tree);q->set_head_oid(head);q->set_target_oid(base);
            leave(Kind::ResetRisk,std::move(r),Response::kResetRisk);
        }
        {
            Request r;auto *q=r.mutable_tag_draft();q->set_tree_id(tree);q->set_target_oid(head);q->set_name("draft-nav");
            leave(Kind::TagDraft,std::move(r),Response::kTagDraft);
        }
        {
            Request r;auto *q=r.mutable_switch_risk();q->set_tree_id(tree);q->set_head_oid(head);q->set_target_oid(base);
            leave(Kind::SwitchRisk,std::move(r),Response::kSwitchRisk);
        }
        {
            Request r;auto *q=r.mutable_commit_attributes();q->set_tree_id(tree);q->set_oid(head);q->set_path_key("focus.txt");
            leave(Kind::CommitAttributes,std::move(r),Response::kCommitAttributes);
        }
        {
            Request r;auto *q=r.mutable_object_metadata();q->set_tree_id(tree);q->set_oid(head);
            leave(Kind::ObjectMetadata,std::move(r),Response::kObjectMetadata);
        }
        {
            Request r;auto *q=r.mutable_large_files();q->set_tree_id(tree);q->set_oid(head);
            leave(Kind::LargeFiles,std::move(r),Response::kLargeFiles);
        }
        for(bool revert:{false,true}){
            Request r;auto *q=revert?r.mutable_revert_preview():r.mutable_cherry_pick_preview();q->set_tree_id(tree);q->set_head_oid(head);q->set_commit_oid(head);
            leave(revert?Kind::RevertPreview:Kind::CherryPickPreview,std::move(r),revert?Response::kRevertPreview:Response::kCherryPickPreview);
        }
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.stagedList_.snapshot_id().empty(),30000);
        {
            Request r;auto *q=r.mutable_amend_draft();q->set_tree_id(tree);q->set_head_oid(head);q->set_staged_snapshot_id(window.stagedList_.snapshot_id());q->set_message("nav fixture");
            observed.Clear();popup=false;window.queue({Kind::AmendDraft,std::move(r)});const auto id=window.active_->request.request_id();
            recent->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&observed.request_id()==id,30000);
            QCOMPARE(observed.result_case(),Response::kAmendDraft);QVERIFY(window.hasRepo_&&!popup);
        }
        // Cancel after a real request, then select an entirely different commit.
        window.historyNav_->click();window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.detailOid_==QString::fromStdString(head),30000);
        popup=false;window.largeFiles_->click();QVERIFY(window.active_);window.cancel_->click();
        window.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.detailOid_==QString::fromStdString(base),30000);
        QVERIFY(window.hasRepo_&&!popup);QCOMPARE(read(".git/index"),index);
        // Replace the repository while another request is pending; its
        // generation and tree must not get applied to the next session.
        const QString first=root_;root_=temp_.filePath("navigation second repository");
        QVERIFY(QDir().mkdir(root_));QVERIFY(git({"init","-q","--template=","-b","main"}));
        QVERIFY(git({"commit","--allow-empty","-qm","new repo"}));const auto second=root_;root_=first;
        window.largeFiles_->click();QVERIFY(window.active_);window.openTrusted(second);
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_&&window.repo_.tree_id()!=tree,30000);
        QVERIFY(!popup&&window.detailOid_.isEmpty());timer.stop();
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void advancedSearchRegexRetainsExactHitList(){
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        int stage=0;bool captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto click=[&](const QString&name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("仓库内搜索")){auto edits=d->findChildren<QLineEdit*>();auto *mode=d->findChild<QComboBox*>();if(edits.size()==2&&mode){edits[0]->setText("he[a-z]+");edits[1]->setText("focus.txt");mode->setCurrentIndex(1);++stage;d->accept();}return;}
            if(stage==1&&d->windowTitle()==QStringLiteral("文件内容搜索结果")){auto *t=d->findChild<QTableWidget*>();if(t&&t->rowCount()==1&&t->item(0,1)->text()=="1"){++stage;t->setCurrentCell(0,0);t->selectRow(0);if(t->item(0,0)->text()=="focus.txt"&&t->item(0,2)->text().contains("head"))captured=captureCommonFixture(d,"GD-063");click("查看命中行上下文");}return;}
            if(stage==2&&d->windowTitle()==QStringLiteral("固定提交文本上下文")){++stage;click("返回命中列表");return;}
            if(stage==3&&d->windowTitle()==QStringLiteral("文件内容搜索结果")){auto *t=d->findChild<QTableWidget*>();if(t&&t->rowCount()==1&&t->item(0,1)->text()=="1")++stage;d->reject();}
        });timer.start();w.advancedSearch_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();QVERIFY(captured);
    }
    void reachableRefNamesRealOrderedCopy(){
        QVERIFY(git({"tag","v-tag"}));MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const auto head=QString::fromStdString(w.repo_.head_oid());bool found=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(d->windowTitle()==QStringLiteral("引用名称解析")){auto *text=d->findChild<QTextEdit*>();auto *check=d->findChild<QCheckBox*>();if(text&&check){text->setPlainText(head+"\n"+head);check->setChecked(true);d->accept();}}
            else if(d->windowTitle()==QStringLiteral("本地引用解析")){auto *list=d->findChild<QListWidget*>();found=list&&list->count()==2&&list->item(0)->text().contains("v-tag")&&list->item(1)->text().contains(head);if(found&&list->item(0)->text().contains(head))captured=captureCommonFixture(d,"GD-072");for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("按原顺序复制")){b->click();break;}}
        });timer.start();w.reachableRefs_->click();QTRY_VERIFY_WITH_TIMEOUT(found&&!w.active_,30000);timer.stop();QVERIFY(captured);QVERIFY(QApplication::clipboard()->text().contains("v-tag"));
    }
    void cherryReviewRealEmptyDialog(){
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool seen=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(d->windowTitle()==QStringLiteral("补丁等价检查"))d->accept();else if(d->windowTitle()==QStringLiteral("补丁匹配")){auto *table=d->findChild<QTableWidget*>();seen=table&&table->rowCount()==0;if(seen)captured=captureCommonFixture(d,"GD-068");d->reject();}
        });timer.start();w.cherryReviewButton_->click();QTRY_VERIFY_WITH_TIMEOUT(seen&&!w.active_,30000);timer.stop();QVERIFY(captured);
    }
    void historicalCompatibilityExactScopeAndRetainedRows_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void historicalCompatibilityExactScopeAndRetainedRows(){
        QFETCH(QString,format);Q_UNUSED(format);
        QVERIFY(QDir().mkpath(QDir(root_).filePath("src")));QVERIFY(write("src/remove space.txt","delete me\n",true));QVERIFY(write("src/keep.txt","keep\n",true));
        QVERIFY(git({"add","--","src"}));QVERIFY(git({"commit","-qm","before deletion"}));
        const auto parent=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"rm","--","src/remove space.txt"}));QVERIFY(git({"commit","-qm","delete selected path"}));
        const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();const auto before=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==tip,30000);
        int phase=0,replies=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_historical_changes())++replies;});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="history fallback watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](const QString &why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==0&&d->windowTitle()==QStringLiteral("历史文件变更")){
                auto *path=d->findChild<QLineEdit*>("historicalChangesPath");auto *count=d->findChild<QComboBox*>("historicalChangesLimit");auto *only=d->findChild<QCheckBox*>("historicalChangesDeletions");
                if(!path||!count||!only||count->currentData().toInt()!=3){fail("actual fixed-range inputs unavailable");return;}path->setText("src");only->setChecked(true);phase=1;if(!postModal(d,"accept"))fail("cannot submit actual history query");return;
            }
            if(phase==1&&d->windowTitle()==QStringLiteral("历史文件变更（日志兼容视图）")){
                auto *compat=d->findChild<QLabel*>("historicalChangesCompatibility"),*scope=d->findChild<QLabel*>("historicalChangesScope"),*commands=d->findChild<QLabel*>("historicalChangesQueryOptions");
                auto *rows=d->findChild<QTableWidget*>("historicalChangesRows");auto *raw=d->findChild<QTextEdit*>("historicalChangesObservedRows");auto *toggle=d->findChild<QPushButton*>("historicalChangesObservedToggle");
                if(!compat||!scope||!commands||!rows||!raw||!toggle||!compat->text().contains("whatchanged")||!scope->text().contains(tip)||!scope->text().contains("src")||!scope->text().contains(QStringLiteral("仅删除"))||!commands->text().contains("--no-merges --max-count=3")||!commands->text().contains("diff-tree")||
                    rows->rowCount()!=1||rows->item(0,0)->text()!=tip||rows->item(0,1)->text()!="src/remove space.txt"||rows->item(0,2)->text()!="D"||raw->isVisible()){
                    fail("actual compatibility query scope/deletion row mismatch");return;}
                const auto id=w.id_;toggle->click();if(!raw->isVisible()||!raw->isReadOnly()||!raw->toPlainText().contains(tip)||!raw->toPlainText().contains(parent)||!raw->toPlainText().contains("src/remove space.txt")||w.id_!=id||w.active_){fail("retained compatibility record opened a new query or wrong evidence");return;}
                toggle->click();rows->setCurrentCell(0,0);rows->selectRow(0);
                for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("查看父版本")&&button->isEnabled()){phase=2;if(!postModal(button,"click"))fail("cannot navigate actual retained parent");return;}
                fail("actual parent navigation unavailable");return;
            }
            fail("unexpected compatibility modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.historicalChanges_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_&&w.detailOid_==parent),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QCOMPARE(replies,1);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(QString::fromUtf8(read(".git/refs/heads/main")).trimmed(),tip);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("src/remove space.txt")));
    }

    void historicalChangesRealDialog(){
        QVERIFY(git({"rm","-f","focus.txt"}));QVERIFY(git({"commit","-qm","delete"}));
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool found=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(d->windowTitle()==QStringLiteral("历史文件变更")){auto *check=d->findChild<QCheckBox*>();if(check)check->setChecked(true);d->accept();}
            else if(d->windowTitle()==QStringLiteral("历史文件变更（日志兼容视图）")){auto *table=d->findChild<QTableWidget*>();found=table&&table->rowCount()==1&&table->item(0,2)->text()=="D";if(found&&table->item(0,1)->text()=="focus.txt"&&table->item(0,0)->text()==QString::fromStdString(w.repo_.head_oid())){table->selectRow(0);captured=captureCommonFixture(d,"GD-070");}d->reject();}
        });timer.start();w.historicalChanges_->click();QTRY_VERIFY_WITH_TIMEOUT(found&&!w.active_,30000);timer.stop();QVERIFY(captured);
    }
    void lastModifiedRealDialog(){
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool found=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||d->windowTitle()!=QStringLiteral("最近修改时间"))return;
            if(auto *t=d->findChild<QTableWidget*>()){found=t->rowCount()==1&&t->item(0,0)->text()=="focus.txt";if(found&&t->item(0,1)->text()==QString::fromStdString(w.repo_.head_oid())){t->selectRow(0);captured=captureCommonFixture(d,"GD-071");}d->reject();}else d->accept();
        });timer.start();w.lastModified_->click();QTRY_VERIFY_WITH_TIMEOUT(found&&!w.active_,30000);timer.stop();QVERIFY(captured);
    }
    void fixedGraphOfflineAndAncestorRealDialogs(){
        QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const auto head=QString::fromStdString(w.repo_.head_oid());const auto index=read(".git/index");
        bool tracking=false,ancestor=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(auto *input=qobject_cast<QInputDialog*>(dialog)){
                if(input->windowTitle()==QStringLiteral("比较共同祖先"))input->setTextValue(head+"\n"+head);
                if(input->windowTitle()==QStringLiteral("共同祖先")){ancestor=input->textValue()==head;input->reject();return;}
                input->accept();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(dialog)){
                tracking=box->text().contains(head)&&box->text().contains(QStringLiteral("本地领先 0，落后 0"));box->accept();return;
            }
            dialog->reject();
        });timer.start();
        w.pages_->setCurrentWidget(w.recentPage_); // sidebar works from outside history
        w.trackingGraph_->click();QTRY_VERIFY_WITH_TIMEOUT(tracking&&!w.active_,30000);
        w.ancestorGraph_->click();QTRY_VERIFY_WITH_TIMEOUT(ancestor&&!w.active_,30000);
        timer.stop();QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }
    void localConfigOverviewAndRemoteMetadataRealDialogs(){
        QVERIFY(git({"config","--local","user.name","private-ui-name"}));
        QVERIFY(git({"config","--local","user.email","private-ui-email@example.invalid"}));
        QVERIFY(git({"config","--local","remote.origin.url","https://private-ui-token@example.invalid/repo"}));
        const auto before=read(".git/config");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        bool config=false,remote=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(dialog->windowTitle()==QStringLiteral("仓库配置与提交身份（只读）")){
                bool found=false,leaked=false;
                for(auto *l:dialog->findChildren<QLabel*>()){
                    found|=l->text().contains("user.name")&&l->text().contains(QStringLiteral("已隐藏"));
                    leaked|=l->text().contains("private-ui");
                }
                config=found&&!leaked;dialog->accept();return;
            }
            if(dialog->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *table=dialog->findChild<QTableWidget*>();
                remote=table&&table->rowCount()==1&&table->item(0,0)->text()=="origin"&&table->item(0,1)->text()=="1 / https";
                dialog->accept();return;
            }
            dialog->reject();
        });
        timer.start();window.localConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(config&&!window.active_,30000);
        window.remoteConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(remote&&!window.active_,30000);timer.stop();
        QCOMPARE(read(".git/config"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void environmentReflectsObservedSessionWithoutQueries_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void environmentReflectsObservedSessionWithoutQueries(){
        QFETCH(QString,format);
        const auto before=read(".git/config");MainWindow window;window.show();window.activateWindow();
        auto inspect=[&]{
            QString report;QTimer::singleShot(0,&window,[&]{
                auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
                for(auto *l:d->findChildren<QLabel*>())report+=l->text()+"\n";d->accept();
            });
            window.environment_->click();return report;
        };
        auto id=window.id_;auto report=inspect();QCOMPARE(window.id_,id);
        QVERIFY(report.contains(qVersion())&&report.contains(QGuiApplication::platformName())&&report.contains(QStringLiteral("尚未收到")));
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        window.gitPath_="unconfirmed-git";id=window.id_;report=inspect();QCOMPARE(window.id_,id);
        QVERIFY(report.contains(git_)&&!report.contains("unconfirmed-git")&&report.contains(QString::fromStdString(window.repo_.object_format()))&&report.contains(QStringLiteral("能力未知")));
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        window.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        id=window.id_;report=inspect();QCOMPARE(window.id_,id);QVERIFY(report.contains(QStringLiteral("批量状态上限")));
        window.historyNav_->click();QVERIFY(inspect().contains(QStringLiteral("能力未知")));
        QCOMPARE(read(".git/config"),before);
    }

    void aliasMetadataThroughRealDialog_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void aliasMetadataThroughRealDialog(){
        QFETCH(QString,format);
        QVERIFY(git({"config","--add","alias.inspect","!echo private-command"}));
        QVERIFY(git({"config","--add","alias.inspect",""}));
        const auto before=read(".git/config");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        int dialogs=0;bool valid=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            ++dialogs;auto *t=d->findChild<QTableWidget*>();
            valid=t&&t->rowCount()==1&&t->item(0,0)->text()=="inspect"&&t->item(0,1)->text()=="2"&&t->item(0,2)->text()=="1"&&t->item(0,3)->text()=="1";
            d->accept();
        });
        timer.start();window.aliasConfig_->click();QTRY_VERIFY_WITH_TIMEOUT(valid&&!window.active_,30000);
        window.aliasConfig_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(dialogs,1);QVERIFY(window.hasRepo_);
        QCOMPARE(read(".git/config"),before);
    }

    void maintenanceSpaceUnitsPackAndStaleNavigation(){
        QVERIFY(git({"commit","-qm","maintenance fixture"}));QVERIFY(git({"repack","-ad"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index");const auto work=read("focus.txt");
        quint64 expectedPackBytes=0;for(const auto &file:QDir(QDir(root_).filePath(".git/objects/pack")).entryInfoList({"pack-*"},QDir::Files))expectedPackBytes+=quint64(file.size());QVERIFY(expectedPackBytes>0);
        const auto exactBytes=QString::number(expectedPackBytes)+" B";
        int stage=0;bool unitsOk=false,verified=false,expectFailure=false,failedPack=false;QString fixturePack;QByteArray packBytes;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=guard.next(window,stage);if(!d)return;
            if(auto *t=d->findChild<QTableWidget*>("maintenanceSpaceRows")){
                auto *u=d->findChild<QComboBox*>("spaceUnits");auto *packs=d->findChild<QComboBox*>("maintenancePackList");
                if(!u||!packs||packs->count()!=1||t->rowCount()!=4||t->columnCount()!=3||!t->item(2,1)||!t->item(0,2)){guard.fail(window,stage,"actual object space table or pack selection absent");return;}
                auto count=t->item(2,1)->text();u->setCurrentIndex(1);auto bytes=t->item(0,2)->text();u->setCurrentIndex(3);
                unitsOk=count=="1"&&count==t->item(2,1)->text()&&bytes==exactBytes&&t->item(0,2)->text().endsWith(" MiB")&&t->item(0,2)->toolTip()==exactBytes&&t->item(2,2)->toolTip().contains(QStringLiteral("不能重复相加"));
                if(!unitsOk){guard.fail(window,stage,"actual unit/count/exact-byte conversion mismatch");return;}
                if(!expectFailure){
                    if(d->windowTitle()!=QStringLiteral("对象空间统计（只读）")){guard.fail(window,stage,"actual object-space dialog identity mismatch");return;}
                    auto *copy=d->findChild<QPushButton*>("maintenanceSpaceCopyRow");auto *copyPack=d->findChild<QPushButton*>("maintenanceSpaceCopyPack");auto *showPacks=d->findChild<QCheckBox*>("maintenanceSpaceShowPacks");auto *looseOnly=d->findChild<QCheckBox*>("maintenanceSpaceLooseOnly");auto *raw=d->findChild<QPushButton*>("maintenanceSpaceRawToggle");auto *rawText=d->findChild<QTextEdit*>("maintenanceSpaceRawStats");
                    if(!copy||!copyPack||!showPacks||!looseOnly||!raw||!rawText||!rawText->isReadOnly()){guard.fail(window,stage,"actual summary copy, filter or raw disclosure controls absent");return;}
                    const auto request=window.id_;const auto packedCount=t->item(0,1)->text(),looseCount=t->item(1,1)->text();
                    t->setCurrentCell(0,0);t->selectRow(0);if(!copy->isEnabled()){guard.fail(window,stage,"selected actual summary row copy disabled");return;}copy->click();
                    if(QApplication::clipboard()->text()!=QStringLiteral("已打包对象\t")+packedCount+"\t"+exactBytes||!copyPack->isEnabled()||packs->toolTip()!=packs->currentText()){guard.fail(window,stage,"actual exact row/pack tooltip mismatch");return;}
                    copyPack->click();if(QApplication::clipboard()->text()!=packs->currentData().toString()||packs->currentData().toString().size()!=(window.repo_.object_format()=="sha256"?64:40)){guard.fail(window,stage,"actual full selected pack ID copy mismatch");return;}
                    showPacks->setChecked(false);if(!t->isRowHidden(0)||!t->isRowHidden(2)||t->isRowHidden(1)||copy->isEnabled()){guard.fail(window,stage,"actual pack filter or stale selection mismatch");return;}
                    looseOnly->setChecked(true);if(!t->isRowHidden(3)||t->isRowHidden(1)){guard.fail(window,stage,"actual loose-only filter mismatch");return;}
                    looseOnly->setChecked(false);showPacks->setChecked(true);raw->click();
                    const auto disclosure=rawText->toPlainText();if(!rawText->isVisible()||!disclosure.contains("count: "+looseCount)||!disclosure.contains("in-pack: "+packedCount)||!disclosure.contains("packs: 1")||disclosure.contains(root_)||window.id_!=request){guard.fail(window,stage,"raw redacted same-result disclosure changed query/scope");return;}
                    raw->click();if(rawText->isVisible()||window.id_!=request){guard.fail(window,stage,"raw disclosure did not close without query");return;}d->layout()->activate();
                    for(int row=0;row<t->rowCount();++row){const auto rect=t->visualItemRect(t->item(row,0));if(t->isRowHidden(row)||!rect.isValid()||rect.top()<0||rect.bottom()>=t->viewport()->height()){guard.fail(window,stage,QStringLiteral("statistics row %1 clipped: view %2, row %3..%4").arg(row).arg(t->viewport()->height()).arg(rect.top()).arg(rect.bottom()));return;}}
                    const QStringList actions{QStringLiteral("校验所选包"),QStringLiteral("读取所选包索引"),QStringLiteral("清理已打包副本（仅预览）"),QStringLiteral("验证提交图索引"),QStringLiteral("验证多包索引"),QStringLiteral("仓库完整性（限定范围）"),QStringLiteral("重新打包（独立副本模拟）"),QStringLiteral("打包引用（独立副本模拟）"),QStringLiteral("原始输出（脱敏统计）"),QStringLiteral("刷新空间统计")};
                    for(const auto &name:actions){QPushButton *actual=nullptr;for(auto *button:d->findChildren<QPushButton*>())if(button->text()==name)actual=button;if(!actual||!actual->isEnabled()||!actual->isVisible()||actual->visibleRegion().boundingRect().height()<actual->height()-2){guard.fail(window,stage,"actual related action clipped or unavailable: "+name);return;}}
                    t->setCurrentCell(0,0);if(!guard.capture(window,stage,d,"GD-125"))return;
                }
                if(expectFailure){fixturePack=".git/objects/pack/"+packs->currentText().chopped(4)+".pack";packBytes=read(fixturePack);const auto file=QDir(root_).filePath(fixturePack);if(packBytes.isEmpty()||!QFile::setPermissions(file,QFile::ReadOwner|QFile::WriteOwner)||!QFile::remove(file)){guard.fail(window,stage,"fixture pack removal failed");return;}}
                ++stage;guard.click(window,stage,d,QStringLiteral("校验所选包"));return;
            }
            if(auto *t=d->findChild<QTableWidget*>("maintenancePackRows")){
                auto *label=d->findChild<QLabel*>("maintenancePackStatus");
                if(expectFailure){failedPack=label&&label->text().contains(QStringLiteral("缺失"))&&t->rowCount()==0;if(!failedPack){guard.fail(window,stage,"actual missing pack refusal mismatch");return;}}
                else {verified=label&&label->text().startsWith(QStringLiteral("校验通过"))&&d->windowTitle()==QStringLiteral("校验包文件（只读）")&&t->rowCount()>0&&t->columnCount()==5&&t->item(0,0)&&t->item(0,4)&&t->item(0,0)->text().size()==(window.repo_.object_format()=="sha256"?64:40)&&t->item(0,4)->text().toULongLong()>0;if(!verified){guard.fail(window,stage,"actual verified object/offset mismatch");return;}if(!guard.capture(window,stage,d,"GD-132"))return;}
                ++stage;guard.post(window,stage,d,"reject");return;
            }guard.fail(window,stage,"unexpected pack verification modal");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(unitsOk&&verified&&guard.captures==QSet<QString>({"GD-125","GD-132"}));
        guard.begin();window.maintenanceSpace_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,2);
        expectFailure=true;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(failedPack);QVERIFY(write(fixturePack,packBytes));
        QVERIFY(QDir(root_).rename(".git/objects",".git/objects-away"));
        window.maintenanceSpace_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QVERIFY(window.status_->text().contains(QStringLiteral("对象目录或文件不可读")));QCOMPARE(stage,4);
        QVERIFY(QDir(root_).rename(".git/objects-away",".git/objects"));
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
    }

    void maintenanceIndexReadsVerifiedRowsAndObjectDetail(){
        QVERIFY(git({"commit","-qm","index fixture"}));QVERIFY(git({"repack","-ad"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index");const auto work=read("focus.txt");
        int stage=0;bool details=false,rowsValid=false;QString selected;bool corrupted=false;QString fixtureIndex;QByteArray raw;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=guard.next(window,stage);if(!d)return;
            if(auto *packs=d->findChild<QComboBox*>("maintenancePackList")){
                if(packs->count()!=1){guard.fail(window,stage,"actual selected pack absent");return;}
                if(corrupted){fixtureIndex=".git/objects/pack/"+packs->currentText();raw=read(fixtureIndex);if(raw.isEmpty()||!QFile::setPermissions(QDir(root_).filePath(fixtureIndex),QFile::ReadOwner|QFile::WriteOwner)||!write(fixtureIndex,raw.left(raw.size()/2))){guard.fail(window,stage,"fixture index corruption failed");return;}}
                ++stage;guard.click(window,stage,d,QStringLiteral("读取所选包索引"));return;
            }
            if(auto *t=d->findChild<QTableWidget*>("maintenanceIndexRows")){
                auto *status=d->findChild<QLabel*>("maintenanceIndexStatus");
                if(corrupted){rowsValid=status&&status->text().contains(QStringLiteral("未完成"))&&t->rowCount()==0;if(!rowsValid){guard.fail(window,stage,"actual corrupted index refusal mismatch");return;}++stage;guard.post(window,stage,d,"accept");return;}
                if(stage==1&&t->rowCount()>0&&t->columnCount()==3){
                    auto *order=d->findChild<QComboBox*>("maintenanceIndexOrder");if(!order){guard.fail(window,stage,"actual index order selector absent");return;}order->setCurrentIndex(1);
                    rowsValid=status&&status->text().contains(QStringLiteral("关联包已校验"))&&d->windowTitle()==QStringLiteral("读取包索引（只读）")&&t->item(0,0)&&t->item(0,1)&&t->item(0,2)&&t->item(0,1)->text().toULongLong()>0&&t->item(0,2)->text().size()==8;
                    if(!rowsValid){guard.fail(window,stage,"actual verified index data/CRC mismatch");return;}
                    selected=t->item(0,0)->text();t->selectRow(0);auto *detail=d->findChild<QPushButton*>("maintenanceIndexDetail");if(!detail||!detail->isEnabled()){guard.fail(window,stage,"actual selected object detail disabled");return;}
                    if(!guard.capture(window,stage,d,"GD-133"))return;++stage;guard.post(window,stage,detail,"click");return;
                }
                if(stage==3){++stage;guard.post(window,stage,d,"accept");return;}
                guard.fail(window,stage,"unexpected index result phase");return;
            }
            if(auto *oid=d->findChild<QLabel*>("maintenanceIndexObjectId")){details=oid->text()==selected&&selected.size()==40;if(!details){guard.fail(window,stage,"actual selected full object detail mismatch");return;}++stage;guard.post(window,stage,d,"accept");return;}
            guard.fail(window,stage,"unexpected index modal");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(rowsValid&&details&&guard.captures.contains("GD-133"));
        corrupted=true;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==6&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(rowsValid);QVERIFY(write(fixtureIndex,raw));
        window.maintenanceSpace_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,6);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
    }

    void maintenancePrunePackedPreviewsWithoutDeletion(){
        QVERIFY(git({"commit","-qm","duplicate fixture"}));QVERIFY(git({"repack","-a"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt");
        int stage=0;bool seen=false,damage=false;QString loosePath,packPath;QByteArray packBytes;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            if(auto *packs=d->findChild<QComboBox*>("maintenancePackList")){
                if(packs->count()!=1){guard.fail(window,stage,"actual selected prune pack absent");return;}
                if(damage){packPath=".git/objects/pack/"+packs->currentText().chopped(4)+".pack";packBytes=read(packPath);if(packBytes.isEmpty()||!QFile::setPermissions(QDir(root_).filePath(packPath),QFile::ReadOwner|QFile::WriteOwner)||!write(packPath,packBytes.left(packBytes.size()/2))){guard.fail(window,stage,"fixture damaged pack setup failed");return;}}
                ++stage;guard.click(window,stage,d,QStringLiteral("清理已打包副本（仅预览）"));return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("maintenancePruneRows")){
                auto *status=d->findChild<QLabel*>("maintenancePruneStatus");
                if(damage){guard.fail(window,stage,"damaged pack unexpectedly returned candidate dialog");return;}
                for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)&&rows->item(i,1)&&rows->item(i,2)&&rows->item(i,2)->text().contains(QStringLiteral("未清理"))&&rows->item(i,1)->text().startsWith("pack-")){
                    auto id=rows->item(i,0)->text();loosePath=".git/objects/"+id.left(2)+"/"+id.mid(2);seen=QFileInfo::exists(QDir(root_).filePath(loosePath));break;}
                if(!seen||!status||!status->text().contains(QStringLiteral("重复副本"))||d->windowTitle()!=QStringLiteral("清理已打包副本（仅预览）")){guard.fail(window,stage,"actual retained loose duplicate/pack proof absent");return;}
                if(!guard.capture(window,stage,d,"GD-127"))return;++stage;guard.post(window,stage,d,"reject");return;
            }guard.fail(window,stage,"unexpected prune modal");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(seen&&guard.captures.contains("GD-127")&&QFileInfo::exists(QDir(root_).filePath(loosePath)));
        damage=true;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==3&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        QVERIFY(window.status_->text().contains(QStringLiteral("停止副本预演")));QVERIFY(write(packPath,packBytes));
        window.maintenanceSpace_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,3);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
        QVERIFY(QFileInfo::exists(QDir(root_).filePath(loosePath)));
    }

    void maintenanceDerivedIndexesMissingAndVerified(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        bool graph=true,missing=true,ok=false;int dialogs=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);const auto before=read(".git/index"),work=read("focus.txt");
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,dialogs);if(!d)return;
            if(d->findChild<QComboBox*>("maintenancePackList")){guard.click(window,dialogs,d,graph?QStringLiteral("验证提交图索引"):QStringLiteral("验证多包索引"));return;}
            if(auto *status=d->findChild<QLabel*>("maintenanceDerivedStatus")){
                auto *rows=d->findChild<QTableWidget*>("maintenanceDerivedRows");ok=rows&&rows->columnCount()==3&&(missing?(rows->rowCount()==0&&status->text().contains(QStringLiteral("尚未建立"))):(rows->rowCount()>0&&status->text().contains(QStringLiteral("校验通过"))));
                if(!ok){guard.fail(window,dialogs,"actual derived index result mismatch");return;}
                if(!missing){const auto title=graph?QStringLiteral("提交图索引（只读）"):QStringLiteral("多包索引（只读）");if(d->windowTitle()!=title||!rows->item(0,0)||!rows->item(0,1)||!rows->item(0,2)||rows->item(0,1)->text().isEmpty()||rows->item(0,2)->text()!=QStringLiteral("通过")||!rows->item(0,0)->text().startsWith(graph?QStringLiteral("提交图层"):QStringLiteral("索引所含包"))){guard.fail(window,dialogs,"actual verified derived layer/pack mismatch");return;}if(!guard.capture(window,dialogs,d,graph?"GD-129":"GD-130"))return;}
                ++dialogs;guard.post(window,dialogs,d,"reject");return;
            }guard.fail(window,dialogs,"unexpected derived index modal");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==1&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(ok);
        graph=false;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==2&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(ok);
        QVERIFY(git({"commit-graph","write","--reachable"}));QVERIFY(git({"repack","-a"}));QVERIFY(git({"multi-pack-index","write"}));
        graph=true;missing=false;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==3&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(ok);
        graph=false;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==4&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(ok&&guard.captures==QSet<QString>({"GD-129","GD-130"}));
        window.maintenanceSpace_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(dialogs,4);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
    }

    void maintenanceIntegrityFiltersActualDanglingAndMissing(){
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"commit","-qm","temporary tip"}));const auto dangling=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"update-ref","refs/heads/main",base}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt");
        int stage=0;bool reachable=false,found=false,missing=false;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            auto *status=d->findChild<QLabel*>("maintenanceIntegrityStatus");auto *rows=d->findChild<QTableWidget*>("maintenanceIntegrityRows");if(!status||!rows||rows->columnCount()!=3){guard.fail(window,stage,"actual integrity result controls absent");return;}
            if(stage==0){
                reachable=status->text().contains(QStringLiteral("检查已完成"));for(int i=0;i<rows->rowCount();++i)if(rows->item(i,2)&&rows->item(i,2)->text()==dangling)reachable=false;
                if(!reachable){guard.fail(window,stage,"actual reachable check mismatch");return;}bool changed=false;for(auto *box:d->findChildren<QCheckBox*>())if(box->text()==QStringLiteral("忽略引用日志")){box->setChecked(true);changed=true;}
                if(!changed){guard.fail(window,stage,"actual reflog scope option absent");return;}++stage;guard.click(window,stage,d,QStringLiteral("重新检查"));return;
            }
            if(stage==1){auto *filter=d->findChild<QComboBox*>("maintenanceIntegrityFilter");if(!filter){guard.fail(window,stage,"actual issue filter absent");return;}filter->setCurrentIndex(1);
                for(int i=0;i<rows->rowCount();++i)if(!rows->isRowHidden(i)&&rows->item(i,0)&&rows->item(i,1)&&rows->item(i,2)&&rows->item(i,0)->text()==QStringLiteral("悬空")&&rows->item(i,1)->text()=="commit"&&rows->item(i,2)->text()==dangling)found=true;
                if(!found||d->windowTitle()!=QStringLiteral("仓库完整性（限定范围、只读）")||!status->text().contains(QStringLiteral("非全仓库健康证明"))){guard.fail(window,stage,"actual dangling/limited integrity proof absent");return;}
                auto *copy=d->findChild<QPushButton*>("maintenanceIntegrityCopyOid");int selected=-1;
                for(int i=0;i<rows->rowCount();++i)if(!rows->isRowHidden(i)&&rows->item(i,2)&&rows->item(i,2)->text()==dangling){selected=i;break;}
                if(!copy||selected<0||rows->item(selected,2)->data(Qt::AccessibleTextRole).toString()!=dangling||
                   !rows->item(selected,2)->toolTip().contains(dangling)||rows->columnWidth(2)<200||
                   rows->rowHeight(selected)<30||rows->viewport()->height()<=rows->rowHeight(selected)){
                    guard.fail(window,stage,"actual dangling OID view/accessibility geometry mismatch");return;}
                rows->setCurrentCell(selected,2);rows->selectRow(selected);
                QApplication::clipboard()->setText("fixture-copy-sentinel");
                if(!copy->isEnabled()){guard.fail(window,stage,"actual selected OID copy unavailable");return;}
                copy->click();if(QApplication::clipboard()->text()!=dangling){guard.fail(window,stage,"actual full OID clipboard mismatch");return;}
                if(!guard.capture(window,stage,d,"GD-124"))return;++stage;
            }else if(stage==2){missing=status->text().contains(QStringLiteral("未完成"));if(!missing){guard.fail(window,stage,"actual missing-object refusal mismatch");return;}++stage;}
            else{guard.fail(window,stage,"unexpected integrity phase");return;}guard.post(window,stage,d,"reject");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceIntegrity_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(reachable&&found&&guard.captures.contains("GD-124"));
        const auto path=QDir(root_).filePath(".git/objects/"+base.left(2)+"/"+base.mid(2));QVERIFY(QFile::setPermissions(path,QFile::ReadOwner|QFile::WriteOwner));QVERIFY(QFile::remove(path));
        guard.begin();QVERIFY(postModal(window.maintenanceIntegrity_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==3&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(missing);
        window.maintenanceIntegrity_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,3);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);
    }

    void maintenanceRepackAndPackRefsSimulateWithoutWrites(){
        QVERIFY(git({"repack","-a"}));QVERIFY(git({"commit","-qm","simulation fixture"}));QVERIFY(git({"branch","side"}));
        QVERIFY(git({"tag","fixture-tag"}));QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));QVERIFY(git({"symbolic-ref","refs/remotes/origin/HEAD","refs/remotes/origin/main"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),branch=read(".git/refs/heads/side");
        bool repack=true,verified=false;int dialogs=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,dialogs);if(!d)return;
            if(d->findChild<QComboBox*>("maintenancePackList")){guard.click(window,dialogs,d,repack?QStringLiteral("重新打包（独立副本模拟）"):QStringLiteral("打包引用（独立副本模拟）"));return;}
            if(auto *rows=d->findChild<QTableWidget*>("maintenanceRepackRows")){
                auto *status=d->findChild<QLabel*>("maintenanceRepackStatus");bool old=false,created=false;for(int i=0;i<rows->rowCount();++i){if(!rows->item(i,0)||!rows->item(i,1)||!rows->item(i,2)||!rows->item(i,3))continue;old|=rows->item(i,3)->text().contains(QStringLiteral("保留"));created|=rows->item(i,3)->text().contains(QStringLiteral("模拟新包"))&&rows->item(i,1)->text().toULongLong()>0&&rows->item(i,2)->text().toULongLong()>0;}
                verified=repack&&old&&created&&status&&status->text().contains(QStringLiteral("独立副本模拟已校验"))&&d->windowTitle()==QStringLiteral("重新打包（独立副本模拟）");
                if(!verified){guard.fail(window,dialogs,"actual retained/new private pack proof mismatch");return;}if(!guard.capture(window,dialogs,d,"GD-131"))return;++dialogs;guard.post(window,dialogs,d,"reject");return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("maintenancePackRefsRows")){
                auto *status=d->findChild<QLabel*>("maintenancePackRefsStatus");bool side=false,symbolic=false;for(int i=0;i<rows->rowCount();++i){if(!rows->item(i,0)||!rows->item(i,1)||!rows->item(i,2)||!rows->item(i,3))continue;side|=rows->item(i,0)->text()=="refs/heads/side"&&rows->item(i,1)->text()==QString::fromUtf8(branch).trimmed()&&rows->item(i,3)->text()==QStringLiteral("模拟打包并保留");symbolic|=rows->item(i,0)->text()=="refs/remotes/origin/HEAD"&&rows->item(i,2)->text()==QStringLiteral("符号引用")&&rows->item(i,3)->text()==QStringLiteral("保留");}
                verified=!repack&&side&&symbolic&&status&&status->text().contains(QStringLiteral("验证已通过"))&&d->windowTitle()==QStringLiteral("打包引用（独立副本模拟）");if(!verified){guard.fail(window,dialogs,"actual retained direct/symbolic reference proof mismatch");return;}
                int selected=-1;const auto exactOid=QString::fromUtf8(branch).trimmed();
                for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)&&rows->item(i,0)->text()=="refs/heads/side"){selected=i;break;}
                auto *copyName=d->findChild<QPushButton*>("maintenancePackRefsCopyName");auto *copyOid=d->findChild<QPushButton*>("maintenancePackRefsCopyOid");
                if(selected<0||!copyName||!copyOid||rows->columnWidth(0)<150||rows->columnWidth(1)<170||
                   rows->item(selected,0)->data(Qt::AccessibleTextRole).toString()!="refs/heads/side"||
                   rows->item(selected,1)->data(Qt::AccessibleTextRole).toString()!=exactOid||
                   !rows->item(selected,0)->toolTip().contains("refs/heads/side")||
                   !rows->item(selected,1)->toolTip().contains(exactOid)){
                    guard.fail(window,dialogs,"actual ref/OID view accessibility mismatch");return;}
                rows->setCurrentCell(selected,0);rows->selectRow(selected);
                QApplication::clipboard()->setText("fixture-copy-sentinel");
                if(!copyName->isEnabled()||!copyOid->isEnabled()){guard.fail(window,dialogs,"actual ref copy unavailable");return;}
                copyName->click();if(QApplication::clipboard()->text()!="refs/heads/side"){guard.fail(window,dialogs,"actual exact full ref copy mismatch");return;}
                copyOid->click();if(QApplication::clipboard()->text()!=exactOid){guard.fail(window,dialogs,"actual exact ref OID copy mismatch");return;}
                if(!guard.capture(window,dialogs,d,"GD-128"))return;++dialogs;guard.post(window,dialogs,d,"reject");return;
            }guard.fail(window,dialogs,"unexpected maintenance simulation modal");
        });
        timer.start();guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==1&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(verified);
        repack=false;guard.begin();QVERIFY(postModal(window.maintenanceSpace_,"click"));QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(dialogs==2&&!window.active_),30000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(verified&&guard.captures==QSet<QString>({"GD-131","GD-128"}));
        window.maintenanceSpace_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(dialogs,2);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/side"),branch);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/packed-refs")));
    }

    void maintenanceLegacyRoutesToGcPrecheckWithoutExecution(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        int stage=0;bool history=false,review=false,busy=false,redundantCapture=false,gcCapture=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *label=d->findChild<QLabel*>("maintenanceRedundantHistory")){
                auto *cap=d->findChild<QLabel*>("maintenanceRedundantCapability");history=label->text().contains(QStringLiteral("未采集"))&&cap&&cap->text().contains(QStringLiteral("不执行"));
                auto *plan=d->findChild<QPushButton*>("maintenanceRedundantPlan");if(plan){if(history&&plan->isEnabled())redundantCapture=captureCommonFixture(d,"GD-134");++stage;plan->click();return;}
            }else if(auto *status=d->findChild<QLabel*>("maintenanceGcStatus")){
                if(stage==1){review=status->text().contains(QStringLiteral("禁止执行"))||status->text().contains(QStringLiteral("暂停回收"));++stage;}
                else if(stage==2){busy=status->text().contains(QStringLiteral("活动锁"));if(busy)gcCapture=captureCommonFixture(d,"GD-123");++stage;}
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("取消")){b->click();return;}
            }
            d->reject();
        });
        timer.start();window.maintenanceRedundant_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!window.active_,30000);QVERIFY(history&&review);
        QVERIFY(write(".git/index.lock","fixture owner",true));window.maintenanceGc_->click();
        QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!window.active_,30000);QVERIFY(busy&&redundantCapture&&gcCapture);QCOMPARE(read(".git/index.lock"),QByteArray("fixture owner"));
        QVERIFY(QFile::remove(QDir(root_).filePath(".git/index.lock")));
        window.maintenanceGc_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,3);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void maintenanceLegacyPassiveDiagnosticOpensScopedAudit_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QString("sha1");QTest::newRow("sha256")<<QString("sha256");
    }
    void maintenanceLegacyPassiveDiagnosticOpensScopedAudit(){
        QFETCH(QString,format);using R=gitdock::v1::Request;
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        QVERIFY(write(".git/index.lock","external fixture owner",true));
        const auto index=read(".git/index"),work=read("focus.txt"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),config=read(".git/config");
        const auto repo=window.core_.taskAudit().currentRepository(),tree=window.core_.taskAudit().currentTree();QVERIFY(!repo.isEmpty()&&!tree.isEmpty());
        const auto startId=window.id_;const auto baseline=window.core_.taskAudit().records();
        int stage=0;quint64 observed=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            if(stage==0){
                auto *history=d->findChild<QLabel*>("maintenanceRedundantHistory");auto *cap=d->findChild<QLabel*>("maintenanceRedundantCapability");auto *logs=d->findChild<QPushButton*>("maintenanceRedundantLogs");
                if(!history||!history->text().contains(QStringLiteral("未采集"))||!cap||!cap->text().contains(QStringLiteral("不执行"))||!logs||!logs->isEnabled()){guard.fail(window,stage,"actual passive component/log route not available");return;}
                observed=window.id_;if(observed<=startId){guard.fail(window,stage,"no actual capability request observed");return;}
                ++stage;guard.post(window,stage,logs,"click");return;
            }
            if(stage==1){
                auto *table=d->findChild<QTableWidget*>("taskAuditTable");auto *filter=d->findChild<QComboBox*>("taskAuditRepositoryFilter");auto *state=d->findChild<QComboBox*>("taskAuditStateFilter");
                if(!table||!filter||filter->currentData().toString()!=repo||!state||state->currentData().toInt()!=0||window.id_!=observed){guard.fail(window,stage,"actual audit not scoped to same repository or issued another request");return;}
                bool query=false;for(int i=0;i<table->rowCount();++i){auto *a=table->item(i,1);auto *v=table->item(i,2);if(a&&v&&a->text()==TaskAudit::actionName(R::kMaintenanceRedundant)&&v->text()==TaskAudit::stateName(TaskAudit::Completed))query=true;}
                if(!query){guard.fail(window,stage,"actual passive capability record missing from scoped audit");return;}
                ++stage;guard.post(window,stage,d,"reject");return;
            }
            guard.fail(window,stage,"unexpected passive diagnostic modal");
        });
        guard.begin();timer.start();guard.post(window,stage,window.maintenanceRedundant_,"click");
        QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_&&!QApplication::activeModalWidget()),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(window.id_,observed);
        const auto records=window.core_.taskAudit().records();int additional=0;
        for(const auto &r:records){bool old=false;for(const auto &b:baseline)if(r.id==b.id){old=true;break;}if(old)continue;++additional;QCOMPARE(r.action,int(R::kMaintenanceRedundant));QCOMPARE(r.tree,tree);QCOMPARE(r.repository,repo);QCOMPARE(r.state,int(TaskAudit::Completed));}
        QCOMPARE(additional,1);QCOMPARE(read(".git/index.lock"),QByteArray("external fixture owner"));QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/config"),config);
    }

    void maintenanceExpiryInvalidatesOldRowsAndOpensCandidate(){
        auto loose=[&]{QSet<QString> out;QDir obj(QDir(root_).filePath(".git/objects"));
            for(auto prefix:obj.entryList(QDir::Dirs|QDir::NoDotAndDotDot))if(prefix.size()==2){
                QDir fan(obj.filePath(prefix));for(auto leaf:fan.entryList(QDir::Files))out.insert(prefix+"/"+leaf);
            }return out;};
        const auto previous=loose();QVERIFY(git({"commit-tree","HEAD^{tree}","-m","unreachable fixture"}));
        const auto added=loose()-previous;QCOMPARE(added.size(),1);
        const auto name=*added.begin();QString oid=name;oid.remove('/');const auto path=QDir(root_).filePath(".git/objects/"+name);
        QVERIFY(QFile::setPermissions(path,QFile::ReadOwner|QFile::WriteOwner));QFile fixture(path);QVERIFY(fixture.open(QIODevice::ReadWrite));
        QVERIFY(fixture.setFileTime(QDateTime::currentDateTimeUtc().addDays(-20),QFileDevice::FileModificationTime));fixture.close();
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt");int stage=0;bool first=false,invalidated=false,empty=false,expiryCapture=false;
        QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto *rows=d->findChild<QTableWidget*>("maintenanceExpiryRows");auto *days=d->findChild<QComboBox*>("maintenanceExpiryDays");auto *status=d->findChild<QLabel*>("maintenanceExpiryStatus");
            if(rows&&days&&status){
                if(stage==0){first=rows->rowCount()==1&&rows->item(0,0)->text()==oid;if(first&&status->text().contains(QStringLiteral("未清理")))expiryCapture=captureCommonFixture(d,"GD-126");days->setCurrentIndex(days->findData(30));
                    invalidated=!rows->isEnabled()&&status->text().contains(QStringLiteral("旧候选无效"));
                    for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("重新预演候选")){++stage;b->click();return;}
                }
                if(stage==1){empty=rows->rowCount()==0;++stage;}
                else if(stage==2&&rows->rowCount()==1){rows->setCurrentCell(0,0);rows->selectRow(0);auto *detail=d->findChild<QPushButton*>("maintenanceExpiryDetail");
                    qInfo()<<"expiry recovery selection"<<rows->currentRow()<<rows->selectionModel()->selectedRows().size()<<rows->item(0,1)->text()<<(detail&&detail->isEnabled());
                    if(detail&&detail->isEnabled()){++stage;detail->click();return;}}
            }
            d->reject();
        });
        timer.start();window.maintenanceExpiry_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!window.active_,30000);QVERIFY(first&&invalidated&&empty&&expiryCapture);
        window.maintenanceExpiry_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!window.active_,30000);
        qInfo()<<"expiry recovery detail"<<window.detailOid_<<oid<<window.status_->text();QCOMPARE(window.detailOid_,oid);
        window.maintenanceExpiry_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,3);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QVERIFY(QFileInfo::exists(path));
    }

    void flow15SharedMaintenanceAndLocalReport_data(){QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);}
    void flow15SharedMaintenanceAndLocalReport(){
        QFETCH(QString,format);
        QByteArray large;large.reserve(512*1024);quint32 x=42;for(int i=0;i<512*1024;++i){x=x*1664525u+1013904223u;large.append(char(x>>24));}
        QVERIFY(write("large.bin",large));QVERIFY(git({"add","large.bin"}));QVERIFY(git({"commit","-qm","FLOW15_PRIVATE_MESSAGE"}));
        QVERIFY(git({"repack","-a"}));const auto linked=temp_.filePath("FLOW15 linked "+QString::number(fixture_));QVERIFY(git({"worktree","add","-qb","flow15-linked",linked}));
        QVERIFY(git({"commit","--allow-empty","-qm","new pack root"}));
        QVERIFY(git({"config","remote.origin.url","https://FLOW15_PRIVATE_TOKEN@example.invalid/private"}));QVERIFY(git({"config","gc.pruneExpire","token=FLOW15_PRIVATE_POLICY"}));
        auto loose=[&]{QSet<QString> out;QDir obj(QDir(root_).filePath(".git/objects"));for(const auto &prefix:obj.entryList(QDir::Dirs|QDir::NoDotAndDotDot))if(prefix.size()==2){QDir fan(obj.filePath(prefix));for(const auto &leaf:fan.entryList(QDir::Files))out.insert(prefix+"/"+leaf);}return out;};
        const auto previous=loose();QVERIFY(git({"commit-tree","HEAD^{tree}","-m","FLOW15_PRIVATE_OBJECT"}));const auto added=loose()-previous;QCOMPARE(added.size(),1);
        const auto objectName=*added.begin();QString objectId=objectName;objectId.remove('/');const auto objectPath=QDir(root_).filePath(".git/objects/"+objectName);
        QVERIFY(QFile::setPermissions(objectPath,QFile::ReadOwner|QFile::WriteOwner));QFile object(objectPath);QVERIFY(object.open(QIODevice::ReadWrite));QVERIFY(object.setFileTime(QDateTime::currentDateTimeUtc().addDays(-20),QFileDevice::FileModificationTime));object.close();
        auto fileBytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        // Byte and filename snapshot includes both checkouts, metadata and
        // every original pack/loose object; no source writes are authorized.
        auto snapshot=[&]{QMap<QString,QByteArray> files;for(const auto &base:{root_,linked}){QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();files.insert(p,fileBytes(p));}}return files;};
        const auto original=snapshot();MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const auto scope=w.core_.taskAudit().currentTree();QVERIFY(!scope.isEmpty());
        QFile foreign(QDir(root_).filePath(".git/index.lock"));QVERIFY(foreign.open(QIODevice::WriteOnly|QIODevice::NewOnly));QVERIFY(foreign.write("FLOW15_PRIVATE_LOCK")>0);QVERIFY(foreign.flush());const auto locked=snapshot();
        const auto output=temp_.filePath("FLOW15 output "+QString::number(fixture_));QVERIFY(QDir().mkdir(output));
        const auto archivePath=QDir(output).filePath("gitdock-diagnostic-flow15.zip"),draftPath=QDir(output).filePath("gitdock-issue-flow15.md");
        auto safe=[&](const QByteArray &b){return !b.contains("FLOW15_PRIVATE_")&&!b.contains("example.invalid")&&!b.contains("flow15-linked")&&!b.contains(objectId.toUtf8())&&!b.contains(root_.toUtf8())&&!b.contains(linked.toUtf8());};
        MaintenanceCaptureDriver guard;int phase=0;QTimer timer;timer.setInterval(10);QByteArray archive,draft;
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,phase);if(!d)return;
            auto require=[&](bool ok,const QString &why){if(!ok)guard.fail(w,phase,why);return ok;};
            auto close=[&]{guard.post(w,phase,d,"reject");};
            if(phase==0){auto *input=qobject_cast<QInputDialog*>(d);if(!require(input!=nullptr,"expected actual task selector"))return;phase=1;guard.post(w,phase,input,"accept");return;}
            if(phase==1){auto *status=d->findChild<QLabel*>("maintenanceTaskStatus");auto *rows=d->findChild<QTableWidget*>("maintenanceTaskRows");if(!require(status&&rows&&rows->rowCount()==3&&status->text().contains(QStringLiteral("活动锁"))&&rows->item(1,2)->text().contains(QStringLiteral("未完成")),"busy maintenance task not begun"))return;phase=2;close();return;}
            if(phase==2){auto *status=d->findChild<QLabel*>("maintenanceGcStatus");auto *rows=d->findChild<QTableWidget*>("maintenanceGcRows");if(!require(status&&rows&&status->text().contains(QStringLiteral("活动锁"))&&rows->item(0,1)->text()==QStringLiteral("未采集"),"busy GC plan not begun"))return;phase=3;close();return;}
            if(phase==3){auto *rows=d->findChild<QTableWidget*>("maintenanceExpiryRows");if(!require(rows&&rows->rowCount()==1&&rows->item(0,0)->text()==objectId,"exact unreachable candidate"))return;phase=4;close();return;}
            if(phase==4){auto *rows=d->findChild<QTableWidget*>("maintenanceSpaceRows");if(!require(rows&&rows->rowCount()==4&&rows->item(2,1)->text()=="1","actual pack inventory"))return;phase=5;guard.click(w,phase,d,QStringLiteral("重新打包（独立副本模拟）"));return;}
            if(phase==5){auto *rows=d->findChild<QTableWidget*>("maintenanceRepackRows");auto *status=d->findChild<QLabel*>("maintenanceRepackStatus");if(!require(rows&&rows->rowCount()>=2&&status&&status->text().contains(QStringLiteral("未改动源仓库")),"verified private repack"))return;phase=6;close();return;}
            if(phase==6){auto *dir=d->findChild<QLineEdit*>("maintenanceDiagnosticDirectory");auto *id=d->findChild<QLineEdit*>("maintenanceDiagnosticId");auto *write=d->findChild<QPushButton*>("maintenanceDiagnosticWrite");auto *status=d->findChild<QLabel*>("maintenanceDiagnosticStatus");auto *manifest=d->findChild<QTableWidget*>("maintenanceDiagnosticManifest");
                if(!require(dir&&id&&write&&status&&manifest&&manifest->rowCount()==2&&write->isEnabled(),"actual statistics-only report"))return;
                QSet<QString> names;for(int i=0;i<manifest->rowCount();++i)names.insert(manifest->item(i,0)->text());if(!require(names==QSet<QString>({"summary.json","README.txt"}),"exact manifest allowlist"))return;
                id->setText("flow15");dir->setText(QDir(output).filePath("missing"));write->click();if(!require(!QFileInfo::exists(archivePath)&&status->text().contains(QStringLiteral("未生成文件")),"invalid destination must not complete"))return;
                dir->setText(output);write->click();archive=fileBytes(archivePath);if(!require(archive.startsWith(QByteArray("PK\x03\x04",4))&&safe(archive)&&status->text().contains(QStringLiteral("读回校验")),"verified safe local archive"))return;
                write->click();if(!require(status->text().contains(QStringLiteral("同名"))&&fileBytes(archivePath)==archive,"archive no overwrite"))return;phase=7;close();return;}
            if(phase==7){auto *dir=d->findChild<QLineEdit*>("maintenanceIssueDirectory");auto *id=d->findChild<QLineEdit*>("maintenanceIssueId");auto *write=d->findChild<QPushButton*>("maintenanceIssueWrite");auto *status=d->findChild<QLabel*>("maintenanceIssueStatus");auto *editor=d->findChild<QTextEdit*>("maintenanceIssueEditor");
                if(!require(dir&&id&&write&&status&&editor&&safe(editor->toPlainText().toUtf8())&&editor->toPlainText().contains("Reproduction steps"),"redacted editable local draft"))return;
                dir->setText(output);id->setText("flow15");const auto initial=editor->toPlainText();editor->setPlainText(QString(129*1024,'x'));write->click();if(!require(!QFileInfo::exists(draftPath)&&status->text().contains(QStringLiteral("未生成文件")),"oversized output must not complete"))return;
                editor->setPlainText(initial+"\nfixture reproduction");write->click();draft=fileBytes(draftPath);if(!require(safe(draft)&&draft.contains("fixture reproduction")&&status->text().contains(QStringLiteral("读回校验")),"verified local draft"))return;
                editor->append("do not overwrite");write->click();if(!require(status->text().contains(QStringLiteral("同名"))&&fileBytes(draftPath)==draft,"draft no overwrite"))return;phase=8;close();return;}
            guard.fail(w,phase,"unexpected FLOW15 modal");
        });
        auto start=[&](QPushButton *button){guard.begin();timer.start();if(!postModal(button,"click"))guard.fail(w,phase,"could not queue actual entry");};
        start(w.maintenanceTask_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        start(w.maintenanceGc_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==3&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(snapshot(),locked);QVERIFY(foreign.isOpen());
        foreign.close();QVERIFY(QFile::remove(foreign.fileName()));QCOMPARE(snapshot(),original);
        start(w.maintenanceExpiry_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==4&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        start(w.maintenanceSpace_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==6&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        start(w.maintenanceDiagnostic_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==7&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        start(w.maintenanceIssue_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==8&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        QCOMPARE(snapshot(),original);QCOMPARE(QDir(output).entryList(QDir::Files|QDir::Hidden),QStringList({"gitdock-diagnostic-flow15.zip","gitdock-issue-flow15.md"}));
        using R=gitdock::v1::Request;QSet<int> seen;for(const auto &r:w.core_.taskAudit().records()){
            QVERIFY(safe(TaskAudit::redacted(r).toUtf8()));if(r.tree!=scope)continue;seen.insert(r.action);
            if(r.action==R::kMaintenanceTask||r.action==R::kMaintenanceGcPlan){QCOMPARE(r.state,int(TaskAudit::Failed));QCOMPARE(r.error,int(gitdock::v1::BUSY));}
        }
        for(int action:{R::kMaintenanceTask,R::kMaintenanceGcPlan,R::kMaintenanceExpiry,R::kMaintenanceSpace,R::kMaintenanceRepackPreview,R::kMaintenanceDiagnosticArchive,R::kMaintenanceIssueDraft})QVERIFY(seen.contains(action));
    }

    void maintenanceDiagnosticAndIssuePublishNewOnly(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        const auto output=temp_.filePath(QString("report output %1").arg(fixture_));QVERIFY(QDir().mkdir(output));
        const auto existing=QDir(output).filePath("gitdock-diagnostic-existing.zip");
        QFile old(existing);QVERIFY(old.open(QIODevice::WriteOnly));QCOMPARE(old.write("keep existing"),qint64(13));old.close();
        auto readOutput=[&](const QString &name){QFile f(QDir(output).filePath(name));return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        int stage=0;bool archive=false,draft=false,collision=false,forbidden=false,archiveCapture=false,issueCapture=false,privacyBlocked=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *dir=d->findChild<QLineEdit*>("maintenanceDiagnosticDirectory")){
                auto *id=d->findChild<QLineEdit*>("maintenanceDiagnosticId");auto *write=d->findChild<QPushButton*>("maintenanceDiagnosticWrite");
                auto *status=d->findChild<QLabel*>("maintenanceDiagnosticStatus");auto *manifest=d->findChild<QTableWidget*>("maintenanceDiagnosticManifest");
                auto *risk=d->findChild<QLabel*>("maintenanceDiagnosticPrivacyRisk");auto *share=d->findChild<QPushButton*>("maintenanceDiagnosticShare");auto *observed=d->findChild<QLabel*>("maintenanceDiagnosticObservedMetadata");
                if(id&&write&&status&&manifest&&manifest->rowCount()==2&&risk&&share&&observed){
                    privacyBlocked=!share->isEnabled()&&risk->text().contains(QStringLiteral("无法保证匿名化"))&&observed->text().contains(QStringLiteral("卷可用空间"));
                    dir->setText(output);id->setText("existing");write->click();collision=status->text().contains(QStringLiteral("同名"))&&readOutput("gitdock-diagnostic-existing.zip")=="keep existing";
                    id->setText("fresh");write->click();auto bytes=readOutput("gitdock-diagnostic-fresh.zip");
                    archive=bytes.startsWith(QByteArray("PK\x03\x04",4))&&status->text().contains(QStringLiteral("读回校验"))&&status->text().contains(QString::fromLatin1(QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex()));
                    privacyBlocked&=!share->isEnabled()&&risk->text().contains(QStringLiteral("敏感信息"))&&status->text().contains(QFileInfo(QDir(output).filePath("gitdock-diagnostic-fresh.zip")).canonicalFilePath());
                    if(archive&&collision&&privacyBlocked)archiveCapture=captureCommonFixture(d,"GD-135");
                    dir->setText(root_);id->setText("forbidden");write->click();forbidden=status->text().contains(QStringLiteral("仓库"))&&!QFileInfo::exists(QDir(root_).filePath("gitdock-diagnostic-forbidden.zip"));
                }
                ++stage;
            }else if(auto *dir=d->findChild<QLineEdit*>("maintenanceIssueDirectory")){
                auto *id=d->findChild<QLineEdit*>("maintenanceIssueId");auto *write=d->findChild<QPushButton*>("maintenanceIssueWrite");
                auto *editor=d->findChild<QTextEdit*>("maintenanceIssueEditor");auto *status=d->findChild<QLabel*>("maintenanceIssueStatus");
                if(id&&write&&editor&&status){
                    dir->setText(output);id->setText("fresh");editor->append("fixture reproduction");write->click();auto text=readOutput("gitdock-issue-fresh.md");
                    draft=text.contains("fixture reproduction")&&status->text().contains(QStringLiteral("读回校验"));
                    if(draft)issueCapture=captureCommonFixture(d,"GD-136");
                    editor->append("should not overwrite");write->click();collision&=status->text().contains(QStringLiteral("同名"))&&readOutput("gitdock-issue-fresh.md")==text;
                }
                ++stage;
            }
            d->reject();
        });
        timer.start();window.maintenanceDiagnostic_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==1&&!window.active_,30000);QVERIFY(archive&&collision&&forbidden&&archiveCapture&&privacyBlocked);
        window.maintenanceIssue_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!window.active_,30000);QVERIFY(draft&&collision&&issueCapture);
        window.maintenanceDiagnostic_->click();QVERIFY(window.active_);window.pages_->setCurrentWidget(window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);QCOMPARE(stage,2);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void maintenancePrivateTaskReadbackDoesNotScheduleOrWrite(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        bool graph=true,ok=false,taskCapture=false;int dialogs=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *input=qobject_cast<QInputDialog*>(d)){if(auto *combo=input->findChild<QComboBox*>())combo->setCurrentIndex(graph?0:1);input->accept();return;}
            if(auto *status=d->findChild<QLabel*>("maintenanceTaskStatus")){
                auto *rows=d->findChild<QTableWidget*>("maintenanceTaskRows");ok=rows&&rows->rowCount()==3&&
                  (graph?status->text().contains(QStringLiteral("已生成并验证")):status->text().contains(QStringLiteral("未建立")));if(ok&&graph)taskCapture=captureCommonFixture(d,"GD-122");++dialogs;
            }
            d->reject();
        });
        timer.start();window.maintenanceTask_->click();QTRY_VERIFY_WITH_TIMEOUT(dialogs==1&&!window.active_,30000);
        QVERIFY(ok&&taskCapture);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/objects/info/commit-graphs")));
        graph=false;window.maintenanceTask_->click();QTRY_VERIFY_WITH_TIMEOUT(dialogs==2&&!window.active_,30000);QVERIFY(ok);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void storagePackIndexAndUnpackActualLocalFlow(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        const auto output=temp_.filePath(QString("pack output %1").arg(fixture_));QVERIFY(QDir().mkdir(output));
#ifdef Q_OS_LINUX
        QVERIFY(QFile::setPermissions(output,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
#endif
        auto readOutput=[&](const QString &name){QFile f(QDir(output).filePath(name));return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        auto sha=[](const QByteArray &data){return QString::fromLatin1(QCryptographicHash::hash(data,QCryptographicHash::Sha256).toHex());};
        int stage=0;bool packed=false,indexed=false,unpacked=false;QString input,packName,indexName;MaintenanceCaptureDriver guard;
        QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(window,stage,why);};
            if(auto *q=qobject_cast<QInputDialog*>(d)){
                if((stage!=0&&stage!=4)||q->windowTitle()!=QStringLiteral("创建本地对象包")||q->textValue()!=(window.detailOid_.isEmpty()?QString::fromStdString(window.repo_.head_oid()):window.detailOid_)){fail("actual fixed object-pack commit selection absent");return;}
                guard.post(window,stage,q,"accept");return;
            }
            if(auto *path=d->findChild<QLineEdit*>("storageInputPath")){
                auto *ok=d->findChild<QPushButton*>("storageInputConfirm");if((stage!=1&&stage!=2&&stage!=3&&stage!=5)||input.isEmpty()||!ok){fail("actual local pack input controls absent");return;}
#ifdef Q_OS_LINUX
                if(stage!=1){auto *consent=d->findChild<QCheckBox*>("storageUnpackSelectedConsent");if(!consent||consent->isChecked()||ok->isEnabled()){fail("explicit selected pack consent not initially blocked");return;}path->setText(QFileInfo(input).canonicalFilePath());consent->setChecked(true);}
                else path->setText(input);
#else
                path->setText(input);
#endif
                if(!ok->isEnabled()){fail("actual input authorization not enabled");return;}guard.post(window,stage,ok,"click");return;
            }
            if(auto *dir=d->findChild<QLineEdit*>("storagePackDirectory")){
                auto *id=d->findChild<QLineEdit*>("storagePackId");auto *pack=d->findChild<QPushButton*>("storagePackWrite");auto *idx=d->findChild<QPushButton*>("storagePackIndexWrite");auto *status=d->findChild<QLabel*>("storagePackStatus");
#ifdef Q_OS_LINUX
                auto *consent=d->findChild<QCheckBox*>("storagePackConsent");auto *companion=d->findChild<QCheckBox*>("storagePackCompanion");
                if((stage!=0&&stage!=4)||!id||!pack||!idx||!status||!consent||consent->isChecked()||!companion||!companion->isChecked()||pack->isEnabled()||idx->isEnabled()||!status->text().contains(QStringLiteral("严格校验完成"))){fail("actual native protected pack controls absent");return;}
                dir->setText(QFileInfo(output).canonicalFilePath());id->setText("fixture");consent->setChecked(true);if(!pack->isEnabled()){fail("explicit pack authorization not accepted");return;}guard.post(window,stage,pack,"click");return;
#else
                if(stage!=0||d->windowTitle()!=QStringLiteral("创建对象包（本地输出）")||!id||!pack||!idx||!status||!pack->isEnabled()||!idx->isEnabled()||!status->text().contains(QStringLiteral("严格校验"))){fail("actual verified pack output controls absent");return;}
                dir->setText(output);id->setText("fixture");pack->click();const auto packFiles=QDir(output).entryList({"gitdock-pack-fixture-*.pack"},QDir::Files);
                if(packFiles.size()!=1){fail("actual new pack not published");return;}packName=packFiles.first();input=QDir(output).filePath(packName);const auto data=readOutput(packName);
                if(!data.startsWith("PACK")||!status->text().contains(QStringLiteral("读回校验"))||!status->text().contains(sha(data))){fail("actual new pack digest/readback mismatch");return;}
                if(!guard.capture(window,stage,d,"GD-137"))return;
                idx->click();const auto idxFiles=QDir(output).entryList({"gitdock-pack-fixture-*.idx"},QDir::Files);
                if(idxFiles.size()!=1){fail("actual new paired index not published");return;}indexName=idxFiles.first();const auto pair=readOutput(indexName);
                packed=!pair.isEmpty()&&status->text().contains(QStringLiteral("读回校验"))&&status->text().contains(sha(pair));
                pack->click();packed&=status->text().contains(QStringLiteral("同名"))&&readOutput(packName)==data;
                if(!packed){fail("actual paired index or no-overwrite proof failed");return;}++stage;guard.post(window,stage,d,"reject");return;
#endif
            }
            if(auto *dir=d->findChild<QLineEdit*>("storageIndexDirectory")){
                auto *id=d->findChild<QLineEdit*>("storageIndexId");auto *write=d->findChild<QPushButton*>("storageIndexWrite");auto *status=d->findChild<QLabel*>("storageIndexStatus");
#ifdef Q_OS_LINUX
                auto *consent=d->findChild<QCheckBox*>("storageIndexConsent");QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(stage!=1||!id||!write||!status||!consent||consent->isChecked()||write->isEnabled()||!labels.contains(sha(readOutput(packName)))){fail("actual native independent index controls absent");return;}
                dir->setText(QFileInfo(output).canonicalFilePath());id->setText("reindex");consent->setChecked(true);if(!write->isEnabled()){fail("explicit index authorization not accepted");return;}guard.post(window,stage,write,"click");return;
#else
                if(stage!=1||d->windowTitle()!=QStringLiteral("创建包索引（本地）")||!id||!write||!status||!write->isEnabled()){fail("actual paired index controls absent");return;}
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                dir->setText(output);id->setText("reindex");write->click();const auto files=QDir(output).entryList({"gitdock-pack-reindex-*.idx"},QDir::Files);
                indexed=files.size()==1&&!readOutput(files.first()).isEmpty()&&readOutput(files.first())==readOutput(indexName)&&labels.contains(sha(readOutput(packName)))&&status->text().contains(QStringLiteral("读回校验"))&&status->text().contains(sha(readOutput(indexName)));
                if(!indexed){fail("actual regenerated index/digest mismatch");return;}if(!guard.capture(window,stage,d,"GD-138"))return;++stage;guard.post(window,stage,d,"reject");return;
#endif
            }
#ifdef Q_OS_LINUX
            if(auto *status=d->findChild<QLabel*>("storagePackPublishStatus")){
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(!status->text().contains(QStringLiteral("独立读回校验"))){fail("actual native protected output not complete");return;}
                if(stage==0){const auto packFiles=QDir(output).entryList({"gitdock-pack-fixture-*.pack"},QDir::Files),idxFiles=QDir(output).entryList({"gitdock-pack-fixture-*.idx"},QDir::Files);if(packFiles.size()!=1||idxFiles.size()!=1){fail("actual pair names absent");return;}packName=packFiles.first();indexName=idxFiles.first();input=QDir(output).filePath(packName);const auto data=readOutput(packName),pair=readOutput(indexName);
                    packed=data.startsWith("PACK")&&!pair.isEmpty()&&labels.contains(sha(data))&&labels.contains(sha(pair));if(!packed){fail("actual durable pair bytes/digests mismatch");return;}if(!guard.capture(window,stage,d,"GD-137"))return;
                }else if(stage==1){const auto files=QDir(output).entryList({"gitdock-pack-reindex-*.idx"},QDir::Files);indexed=files.size()==1&&!readOutput(files.first()).isEmpty()&&readOutput(files.first())==readOutput(indexName)&&labels.contains(sha(readOutput(indexName)));if(!indexed){fail("actual independent index readback mismatch");return;}if(!guard.capture(window,stage,d,"GD-138"))return;}
                else{fail("unexpected protected output result");return;}++stage;guard.post(window,stage,d,"reject");return;
            }
#endif
            if(auto *status=d->findChild<QLabel*>("storageUnpackStatus")){
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
#ifdef Q_OS_LINUX
                auto *again=d->findChild<QPushButton*>("storageUnpackRecheck");
                if(stage==3){const auto bytes=readOutput("corrupt.pack");const int width=window.repo_.object_format()=="sha256"?32:20;
                    if(!again||again->isEnabled()||!status->text().contains(QStringLiteral("校验失败"))||!status->text().contains(QStringLiteral("无法确定"))||!status->text().contains(QString("[%1, %2)").arg(bytes.size()-width).arg(bytes.size()))||!labels.contains(sha(bytes))||!labels.contains(QStringLiteral("没有正式导入按钮"))){fail("actual selected checksum failure range or blocked action mismatch");return;}
                    if(!guard.capture(window,stage,d,"GD-139-checksum-refusal"))return;stage=6;guard.post(window,stage,d,"reject");return;}
                if(stage==5){const auto bytes=readOutput("stale-copy.pack");if(!again||!again->isEnabled()||!status->text().contains(QStringLiteral("严格校验通过"))||!labels.contains(sha(bytes))){fail("actual fresh selected pack recheck absent");return;}auto changed=bytes;changed[changed.size()-1]=char(changed.at(changed.size()-1)^1);QFile external(input);if(!external.open(QIODevice::WriteOnly|QIODevice::Truncate)||external.write(changed)!=changed.size()){fail("controlled fixture pack change failed");return;}external.close();stage=7;guard.post(window,stage,again,"click");return;}
                if(!again||!again->isEnabled()){fail("actual valid selected recheck missing");return;}
#endif
                unpacked=stage==2&&d->windowTitle()==QStringLiteral("解包对象（仅预检）")&&status->text().contains(QStringLiteral("严格校验通过"))&&status->text().contains(QStringLiteral("未导入"))&&labels.contains(sha(readOutput(packName)))&&labels.contains(QStringLiteral("没有正式导入按钮"));
                if(!unpacked){fail("actual private unpack scope/digest mismatch");return;}if(!guard.capture(window,stage,d,"GD-139"))return;++stage;guard.post(window,stage,d,"reject");return;
            }
            fail("unexpected storage pack/index/unpack modal");
        });
        auto start=[&](QPushButton *button){guard.begin();timer.start();guard.post(window,stage,button,"click");};
        start(window.storagePack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(packed);
        start(window.storageIndex_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(indexed);
        start(window.storageUnpack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==3&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(unpacked&&guard.captures==QSet<QString>({"GD-137","GD-138","GD-139"}));
#ifdef Q_OS_LINUX
        // Fresh explicit plan cannot overwrite either already published
        // member. Observe the real refusal and preserve both original bytes.
        const auto oldPack=readOutput(packName),oldIndex=readOutput(indexName);bool collision=false;stage=4;
        connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(stage==4&&r.has_failure()&&r.failure().code()==gitdock::v1::INVALID_REQUEST&&QString::fromStdString(r.failure().message()).contains(QStringLiteral("同名")))collision=true;});
        start(window.storagePack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(collision&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(collision);QCOMPARE(readOutput(packName),oldPack);QCOMPARE(readOutput(indexName),oldIndex);stage=3;
#endif
        auto bad=readOutput(packName);bad[bad.size()-1]=char(bad.at(bad.size()-1)^1);
        input=QDir(output).filePath("corrupt.pack");QFile corrupted(input);QVERIFY(corrupted.open(QIODevice::WriteOnly));QCOMPARE(corrupted.write(bad),qint64(bad.size()));corrupted.close();
#ifdef Q_OS_LINUX
        start(window.storageUnpack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==6&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(stage,6);QCOMPARE(readOutput("corrupt.pack"),bad);
        // A fresh actual selected file is verified, then changed externally
        // while its real result is open. Recheck cannot use stale bytes.
        input=QDir(output).filePath("stale-copy.pack");QFile staleFile(input);QVERIFY(staleFile.open(QIODevice::WriteOnly|QIODevice::NewOnly));const auto originalPack=readOutput(packName);QCOMPARE(staleFile.write(originalPack),qint64(originalPack.size()));staleFile.close();bool stale=false;stage=5;
        connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(stage==7&&r.has_failure()&&r.failure().code()==gitdock::v1::STALE_CONTEXT)stale=true;});
        start(window.storageUnpack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==7&&stale&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(stale);QCOMPARE(readOutput(packName),originalPack);
#else
        start(window.storageUnpack_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(!window.active_&&window.status_->text().contains(QStringLiteral("校验失败"))),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(stage,3);
#endif
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void storageStaticAndCapabilityObservedWithoutServiceLaunch(){
        QVERIFY(git({"repack","-a"}));QVERIFY(git({"branch","side"}));QVERIFY(git({"tag","-a","fixture-tag","-m","fixture"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),staticRefs=read(".git/info/refs"),staticPacks=read(".git/objects/info/packs");
        bool staticOk=false,capOk=false,archiveFallback=false;const uint port=29418;gitdock::v1::StorageCapability observed;gitdock::v1::StorageStaticInfo staticInfo;int staticReceipts=0,capabilityReceipts=0;
        // A passive receipt observer must run before the unchanged production
        // slot enters its nested modal loop; otherwise its direct signal slot
        // cannot run until the assertions have already closed that modal.
        QVERIFY(disconnect(&window.core_,&CoreClient::response,&window,&MainWindow::result));
        connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(r.has_storage_capability()){++capabilityReceipts;observed=r.storage_capability();}if(r.has_storage_static_info()){++staticReceipts;staticInfo=r.storage_static_info();}});
        connect(&window.core_,&CoreClient::response,&window,&MainWindow::result);int stage=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            if(d->objectName()=="storageListenerPortSelector"){
                auto *spin=d->findChild<QSpinBox*>("storageListenerPort");auto *actions=d->findChild<QDialogButtonBox*>("storageListenerPortActions");
                auto *ok=actions?actions->button(QDialogButtonBox::Ok):nullptr;
                if(stage!=1||!spin||!ok||!spin->isVisible()||!spin->isEnabled()||!ok->isVisible()||!ok->isEnabled()||spin->minimum()!=1||spin->maximum()!=65535){guard.fail(window,stage,"actual named listener selector/OK missing");return;}
                spin->setValue(int(port));spin->interpretText();bool textOk=false;const auto displayed=spin->locale().toInt(spin->cleanText(),&textOk);
                if(!textOk||displayed!=int(port)||spin->value()!=int(port)){guard.fail(window,stage,"actual selected integer not reflected in visible editor");return;}
                guard.post(window,stage,ok,"click");return;
            }
            if(auto *input=qobject_cast<QInputDialog*>(d)){
                auto *combo=input->findChild<QComboBox*>();if((stage!=1&&stage!=2)||!combo||combo->count()<=5){guard.fail(window,stage,"actual storage selector absent");return;}combo->setCurrentIndex(stage==1?5:4);guard.post(window,stage,input,"accept");return;}
            if(auto *status=d->findChild<QLabel*>("storageStaticStatus")){
                auto *rows=d->findChild<QTableWidget*>("storageStaticRows");auto *exact=d->findChild<QLabel*>("storageStaticExactReadback");
                const bool dialogIdentity=stage==0&&d->windowTitle()==QStringLiteral("静态服务元数据（独立副本模拟）");
                const bool cells=rows&&rows->rowCount()==2&&rows->columnCount()==3&&rows->item(0,0)&&rows->item(1,0)&&rows->item(0,1)&&rows->item(1,1)&&rows->item(0,2)&&rows->item(1,2);
                const bool receipt=staticReceipts==1&&staticInfo.tree_id()==window.repo_.tree_id()&&staticInfo.verified()&&staticInfo.independent_ref_catalog_verified()&&staticInfo.source_snapshot_rechecked()&&staticInfo.direct_refs()==3&&staticInfo.peeled_refs()==1&&staticInfo.packs()==1&&staticInfo.info_refs_bytes()>0&&staticInfo.info_packs_bytes()>0;
                const bool names=cells&&rows->item(0,0)->text()=="info/refs"&&rows->item(1,0)->text()=="objects/info/packs";
                const bool counts=cells&&rows->item(0,1)->text()==QString::number(staticInfo.direct_refs())&&rows->item(1,1)->text()==QString::number(staticInfo.packs());
                const bool hashes=cells&&rows->item(0,2)->text().size()==64&&rows->item(1,2)->text().size()==64&&rows->item(0,2)->text()==QString::fromStdString(staticInfo.info_refs_sha256())&&rows->item(1,2)->text()==QString::fromStdString(staticInfo.info_packs_sha256())&&rows->item(0,2)->toolTip()==rows->item(0,2)->text()&&rows->item(1,2)->toolTip()==rows->item(1,2)->text();
                const bool sourceUntouched=status->text().contains(QStringLiteral("源仓库未更新")),peeled=exact&&exact->text().contains(QStringLiteral("剥离标签引用 1"));
                staticOk=dialogIdentity&&cells&&receipt&&names&&counts&&hashes&&sourceUntouched&&peeled;
                if(!staticOk){guard.fail(window,stage,QStringLiteral("actual independent static service metadata rows mismatch: dialog=%1 cells=%2 receipts=%3 verifiedReceipt=%4 names=%5 counts=%6 hashes=%7 sourceUntouched=%8 peeled=%9; real direct=%10 peeled=%11 packs=%12").arg(dialogIdentity).arg(cells).arg(staticReceipts).arg(receipt).arg(names).arg(counts).arg(hashes).arg(sourceUntouched).arg(peeled).arg(staticInfo.direct_refs()).arg(staticInfo.peeled_refs()).arg(staticInfo.packs()));return;}if(!guard.capture(window,stage,d,"GD-147"))return;++stage;
            }else if(auto *history=d->findChild<QLabel*>("storageCapabilityHistory")){
                auto *status=d->findChild<QLabel*>("storageCapabilityStatus");
                if(stage==1){auto *listener=d->findChild<QLabel*>("storageListenerObservation");
                    const bool daemon=status&&status->text().contains("daemon"),noHistory=history->text().contains(QStringLiteral("未采集"));
                    const bool typed=capabilityReceipts==1&&observed.kind()==gitdock::v1::STORAGE_COMPONENT_KIND_DAEMON&&observed.command()=="daemon"&&observed.checked()&&!observed.history_collected()&&observed.tree_id()==window.repo_.tree_id()&&observed.listener_port()==port;
                    const bool visiblePort=listener&&listener->text().contains(QString::number(port)),noNetwork=listener&&listener->text().contains(QStringLiteral("未绑定、未连接")),noStopClaim=listener&&listener->text().contains(QStringLiteral("不能宣称 Git 服务已停止"));
                    const bool coherent=(!observed.ipv4_listening()||observed.ipv4_observed())&&(!observed.ipv6_listening()||observed.ipv6_observed());
#if !defined(Q_OS_LINUX)
                    const bool platformUnknown=!observed.ipv4_observed()&&!observed.ipv6_observed()&&!observed.ipv4_listening()&&!observed.ipv6_listening();
#else
                    const bool platformUnknown=true; // Linux may actually read either table or truthfully report unknown.
#endif
                    capOk=daemon&&noHistory&&typed&&visiblePort&&noNetwork&&noStopClaim&&coherent&&platformUnknown;
                    if(!capOk){guard.fail(window,stage,QStringLiteral("actual selected daemon listener observation mismatch: daemon=%1 noHistory=%2 typed=%3 receiptPort=%4 visiblePort=%5 noNetwork=%6 noStopClaim=%7 coherent=%8 platformSafe=%9").arg(daemon).arg(noHistory).arg(typed).arg(observed.listener_port()).arg(visiblePort).arg(noNetwork).arg(noStopClaim).arg(coherent).arg(platformUnknown));return;}
                    const auto v4=observed.ipv4_observed()?QStringLiteral("IPv4 观测监听记录 %1").arg(observed.ipv4_listening()):QStringLiteral("IPv4 未知");
                    const auto v6=observed.ipv6_observed()?QStringLiteral("IPv6 观测监听记录 %1").arg(observed.ipv6_listening()):QStringLiteral("IPv6 未知");
                    if(!listener->text().contains(v4)||!listener->text().contains(v6)||!d->windowTitle().startsWith("GD-148")){guard.fail(window,stage,"displayed listener counts do not match native observation");return;}
                    if(!guard.capture(window,stage,d,"GD-148-selected-local-listener"))return;++stage;
                }else if(stage==2){auto *fallback=d->findChild<QPushButton*>("storageLocalArchiveFallback");QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                    if(capabilityReceipts!=2||!fallback||!fallback->isEnabled()||!fallback->isVisible()||observed.kind()!=gitdock::v1::STORAGE_COMPONENT_KIND_UPLOAD_ARCHIVE||observed.listener_port()!=0||!status||!status->text().contains("upload-archive")||!d->windowTitle().startsWith("GD-146")||!labels.contains(QStringLiteral("远程归档能力、版本和参数未获取"))){guard.fail(window,stage,"local archive fallback missing");return;}
                    // GD146-B observed capability limit and real local export entry, not remote archive settings.
                    if(!guard.capture(window,stage,d,"GD-146-remote-archive-unknown"))return;
                    stage=3;guard.post(window,stage,fallback,"click");return;}
                else{guard.fail(window,stage,"unexpected capability");return;}
            }else if(stage==3){auto *revision=d->findChild<QLineEdit*>("snapshotExportRevision");auto *prefix=d->findChild<QLineEdit*>("snapshotExportPrefix");auto *consent=d->findChild<QCheckBox*>("snapshotExportConfirm");archiveFallback=revision&&prefix&&consent&&!consent->isChecked()&&revision->text()=="HEAD";if(!archiveFallback){guard.fail(window,stage,"local archive fallback not separate consent");return;}stage=4;}
            else{guard.fail(window,stage,"unexpected static/service observation modal");return;}guard.post(window,stage,d,"reject");
        });
        guard.begin();timer.start();guard.post(window,stage,window.storageStatic_,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(staticOk&&guard.captures.contains("GD-147"));
        guard.begin();timer.start();guard.post(window,stage,window.storageCapability_,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(capOk);
        const auto beforeFallback=window.id_;guard.begin();timer.start();guard.post(window,stage,window.storageCapability_,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(archiveFallback);
        QVERIFY(guard.captures==QSet<QString>({"GD-147","GD-148-selected-local-listener","GD-146-remote-archive-unknown"}));
        QCOMPARE(window.id_,beforeFallback+1); // capability observation only, no archive execution
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
        QCOMPARE(read(".git/info/refs"),staticRefs);QCOMPARE(read(".git/objects/info/packs"),staticPacks);
    }


#if defined(Q_OS_LINUX)
    void storageStaticExplicitLocalZipReadback(){
        QVERIFY(git({"repack","-a"}));QVERIFY(git({"branch","side"}));QVERIFY(git({"tag","-a","fixture-tag","-m","fixture"}));
        const auto index=read(".git/index"),live=read("focus.txt"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),refs=read(".git/info/refs"),packs=read(".git/objects/info/packs");
        QTemporaryDir output;QVERIFY(output.isValid());QVERIFY(QFile::setPermissions(output.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const auto target=QDir(output.path()).filePath("gitdock-static-metadata.zip");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        gitdock::v1::StorageStaticInfo plan;gitdock::v1::StorageStaticExportResult result;QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_storage_static_info())plan=r.storage_static_info();if(r.has_storage_static_export())result=r.storage_static_export();});connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        int phase=0;QString problem;QPointer<QDialog> preview;FixtureFileChooser chooser;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);
        auto fail=[&](const QString &why){if(problem.isEmpty())problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
        auto hash=[](const QByteArray &data){return QString::fromLatin1(QCryptographicHash::hash(data,QCryptographicHash::Sha256).toHex());};
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>25000)fail("static output watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(phase==1){if(auto *f=qobject_cast<QFileDialog*>(d)){if(!chooser.drive(f,output.path(),true,&w,[&]{phase=2;},[&]{fail("selected directory changed on accept");}))fail("actual directory chooser mismatch");}return;}
            if(phase==0){auto *choose=d->findChild<QPushButton*>("storageStaticExportChoose");auto *confirm=d->findChild<QPushButton*>("storageStaticExportConfirm");auto *consent=d->findChild<QCheckBox*>("storageStaticExportConsent");
                if(!choose||!choose->isEnabled()||!confirm||confirm->isEnabled()||!consent||consent->isChecked()||!plan.verified()||plan.export_plan_id().size()!=32||QFileInfo::exists(target)){fail("actual static plan/explicit consent absent");return;}
                preview=d;phase=1;if(!postModal(choose,"click"))fail("cannot queue real directory chooser");return;}
            if(phase==2){if(d!=preview)return;auto *dir=d->findChild<QLineEdit*>("storageStaticExportDirectory");auto *id=d->findChild<QLineEdit*>("storageStaticExportName");auto *consent=d->findChild<QCheckBox*>("storageStaticExportConsent");auto *confirm=d->findChild<QPushButton*>("storageStaticExportConfirm");
                if(!dir||dir->text()!=QFileInfo(output.path()).canonicalFilePath()||!id||id->text()!="metadata"||!consent||consent->isChecked()||!confirm||confirm->isEnabled()||QFileInfo::exists(target)){fail("real directory and new-only consent mismatch");return;}
                consent->setChecked(true);if(!confirm->isEnabled()){fail("actual consent did not enable publication");return;}phase=3;if(!postModal(confirm,"click"))fail("could not queue explicit ZIP confirmation");return;}
            if(phase==3){auto *status=d->findChild<QLabel*>("storageStaticExportResult");QFile file(target);if(!status||!status->text().contains(QStringLiteral("独立读回核验"))||!file.open(QIODevice::ReadOnly)){fail("actual local receipt/file absent");return;}
                const auto bytes=file.readAll();if(!result.destination_created()||!result.published_verified()||!result.source_snapshot_rechecked()||result.export_plan_id()!=plan.export_plan_id()||quint64(bytes.size())!=result.zip_bytes()||result.zip_bytes()!=plan.export_zip_bytes()||hash(bytes)!=QString::fromStdString(result.zip_sha256())||result.zip_sha256()!=plan.export_zip_sha256()){fail("actual ZIP receipt/digest mismatch");return;}
                // Independent bounded local-header parsing: exact two names,
                // raw bytes and lengths equal the earlier native file digests.
                qsizetype at=0;auto u16=[&](qsizetype p){return quint16(uchar(bytes[p]))|(quint16(uchar(bytes[p+1]))<<8);};auto u32=[&](qsizetype p){return quint32(u16(p))|(quint32(u16(p+2))<<16);};
                const QList<QByteArray> names={"info/refs","objects/info/packs"};const QStringList digests={QString::fromStdString(plan.info_refs_sha256()),QString::fromStdString(plan.info_packs_sha256())};const QList<quint64> sizes={plan.info_refs_bytes(),plan.info_packs_bytes()};
                for(int i=0;i<2;++i){if(at<0||at+30>bytes.size()||bytes.mid(at,4)!=QByteArray("PK\x03\x04",4)||u16(at+6)!=0||u16(at+8)!=0||u16(at+28)!=0){fail("actual ZIP local header invalid");return;}
                    const auto n=u16(at+26);const auto count=u32(at+22);if(count!=u32(at+18)||count!=sizes[i]||quint64(at)+30+n+count>quint64(bytes.size())||bytes.mid(at+30,n)!=names[i]||hash(bytes.mid(at+30+n,count))!=digests[i]){fail("actual ZIP member mismatch");return;}at+=30+n+count;}
                if(bytes.mid(at,4)!=QByteArray("PK\x01\x02",4)){fail("actual ZIP central directory absent");return;}
                if(!captureCommonFixture(d,"GD-147-local-output-verified")){fail("actual local output capture failed");return;}phase=4;postModal(d,"reject");return;}
        });timer.start();QVERIFY(postModal(w.storageStatic_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==4&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(phase,4);
        QCOMPARE(QDir(output.path()).entryList(QDir::Files|QDir::Hidden),QStringList({"gitdock-static-metadata.zip"}));
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),live);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/info/refs"),refs);QCOMPARE(read(".git/objects/info/packs"),packs);
        bool audited=false;for(const auto &record:w.core_.taskAudit().records())if(record.action==gitdock::v1::Request::kStorageStaticExport){QCOMPARE(record.state,int(TaskAudit::Completed));audited=true;}QVERIFY(audited);
    }
#endif

    void ignoreEditorPrivateTrackedWarningStaleAndExplicitStage(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool warningOk=false,draftOk=false,saveOk=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ignoreEditorPreview")){
                auto *edit=d->findChild<QTextEdit*>("ignoreEditorRules");
                if(stage==0){edit->setPlainText("/local.properties\n/target/\n!README.md\n");d->findChild<QCheckBox*>("ignoreEditorStage")->setChecked(true);d->findChild<QCheckBox*>("ignoreEditorReadme")->setChecked(true);}
                else draftOk=edit->toPlainText().contains("/local.properties")&&d->findChild<QCheckBox*>("ignoreEditorStage")->isChecked()&&d->findChild<QCheckBox*>("ignoreEditorReadme")->isChecked();
                run->click();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("ignoreEditorHits")){
                warningOk=rows->rowCount()==5&&rows->item(0,0)->text()=="local.properties"&&rows->item(0,1)->text().contains(QStringLiteral("仍受跟踪"))&&d->findChild<QLabel*>("ignoreEditorTrackedWarning");
                if(stage==0){++stage;d->findChild<QPushButton*>("ignoreEditorAdvance")->click();return;}
                if(stage==1){++stage;d->findChild<QPushButton*>("ignoreEditorSave")->click();return;}
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(box->objectName()=="ignoreEditorConfirm"){box->button(QMessageBox::Yes)->click();return;}}
            if(auto *status=d->findChild<QLabel*>("ignoreEditorSaveStatus")){
                auto *tracked=d->findChild<QLabel*>("ignoreEditorSavedTracked");
                saveOk=status->text().contains(QStringLiteral("共享规则暂存：成功"))&&status->text().contains(QStringLiteral("README 暂存：成功"))&&tracked&&tracked->text().contains("local.properties")&&tracked->text().contains("notes.txt");++stage;d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ignoreEditor_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!window.active_,30000);QVERIFY(warningOk&&draftOk&&saveOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);QVERIFY(read(".gitignore").isEmpty());
    }

    void undoEvidenceActualPreviewAndNoVersionRefusal(){
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(write("focus.txt","changed\n"));QVERIFY(git({"commit","-qam","selected"}));QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),remote=read(".git/refs/remotes/origin/main");
        bool planOk=false,previewOk=false,missingOk=false,backupOk=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("undoPlanRun")){if(stage==2)d->findChild<QComboBox*>("undoSourceKind")->setCurrentIndex(1);run->click();return;}
            if(auto *status=d->findChild<QLabel*>("undoPlanStatus")){
                auto *preview=d->findChild<QPushButton*>("undoPlanPreview");
                if(stage==0){planOk=status->text().contains(QStringLiteral("引用数：1"))&&status->text().contains(QStringLiteral("真实发布状态未知"))&&preview&&preview->isEnabled();++stage;preview->click();return;}
                if(stage==2){missingOk=preview&&!preview->isEnabled()&&status->text().contains(QStringLiteral("无法从操作日志重构"));++stage;d->findChild<QPushButton*>("undoPlanBackup")->click();return;}
            }
            if(d->windowTitle().contains(QStringLiteral("还原提交模拟"))){
                auto *rows=d->findChild<QTableWidget*>();previewOk=rows&&rows->rowCount()==1&&rows->item(0,0)->text()=="focus.txt";++stage;d->reject();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("undoBackupRows")){backupOk=rows->rowCount()==0&&d->findChild<QLabel*>("undoBackupStatus");++stage;d->reject();return;}
            d->reject();
        });
        timer.start();window.undoPreflight_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!window.active_,30000);QVERIFY(planOk&&previewOk);
        window.undoPreflight_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!window.active_,30000);QVERIFY(missingOk&&backupOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/refs/remotes/origin/main"),remote);
    }

    void fileOperationsPrivateRestoreBackupAndCleanStale(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool restoreOk=false,backupOk=false,cleanPlanOk=false,cleanRecheckOk=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("fileOperationPlanRun")){
                if(stage>=2){d->findChild<QComboBox*>("fileOperationKind")->setCurrentIndex(3);d->findChild<QCheckBox*>("fileOperationHazard")->setChecked(true);d->findChild<QCheckBox*>("fileOperationIgnored")->setChecked(true);}
                run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){
                if(box->objectName()=="fileOperationBackupConfirm")backupOk=box->defaultButton()==box->button(QMessageBox::Cancel)&&box->text().contains(QStringLiteral("摘要"));
                if(auto *yes=box->button(QMessageBox::Yes)){yes->click();return;}box->reject();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("fileOperationRows")){
                if(stage==0){++stage;d->findChild<QPushButton*>("fileOperationExecute")->click();return;}
                if(stage==1){restoreOk=rows->rowCount()==10&&rows->item(0,1)->text()!=rows->item(0,2)->text()&&rows->item(0,3)->text()==rows->item(0,4)->text()&&window.fileOperationState_.backup_count()==1;++stage;d->findChild<QPushButton*>("fileOperationNew")->click();return;}
                if(stage==2){auto *candidate=d->findChild<QLabel*>("fileOperationCandidates");cleanPlanOk=candidate&&candidate->text().contains("scratch/")&&candidate->text().contains("ignored.tmp")&&!d->findChild<QPushButton*>("fileOperationExecute")->isEnabled();++stage;d->findChild<QPushButton*>("fileOperationCleanRecheck")->click();return;}
            }
            if(auto *status=d->findChild<QLabel*>("fileOperationCleanStatus")){
                auto *changes=d->findChild<QLabel*>("fileOperationCleanChanges");cleanRecheckOk=status->text().contains(QStringLiteral("旧确认已失效"))&&changes&&changes->text().contains("late.txt");++stage;d->reject();return;
            }
            d->reject();
        });
        timer.start();window.fileOperation_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!window.active_,30000);QVERIFY(restoreOk&&backupOk&&cleanPlanOk&&cleanRecheckOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }

    void fileOperationsStashConflictAndCommittedIgnoreActual(){
        QVERIFY(write(".gitignore","*.tmp\n!keep.tmp\n",true));QVERIFY(git({"add","--",".gitignore"}));QVERIFY(git({"commit","-qm","fixture ignore"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool stashOk=false,conflictOk=false,ignoreOk=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("fileOperationPlanRun")){
                d->findChild<QComboBox*>("fileOperationKind")->setCurrentIndex(stage==0?4:5);
                if(stage==0)d->findChild<QCheckBox*>("fileOperationUntracked")->setChecked(true);
                else d->findChild<QCheckBox*>("fileOperationHazard")->setChecked(true);
                run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(auto *yes=box->button(QMessageBox::Yes)){yes->click();return;}box->reject();return;}
            if(auto *status=d->findChild<QLabel*>("fileOperationStatus")){
                if(stage==0||stage==2){++stage;d->findChild<QPushButton*>("fileOperationExecute")->click();return;}
                if(stage==1){stashOk=window.fileOperationState_.new_stash()&&window.fileOperationState_.backup_count()==1&&d->findChild<QLabel*>("fileOperationStashResult");++stage;d->findChild<QPushButton*>("fileOperationNew")->click();return;}
                if(stage==3){conflictOk=window.fileOperationState_.conflicts_size()==1&&window.fileOperationState_.stash_oid()==window.fileOperationState_.original_stash()&&d->findChild<QLabel*>("fileOperationConflicts")&&!d->findChild<QPushButton*>("fileOperationExecute")->isEnabled();++stage;d->reject();return;}
            }
            if(auto *run=d->findChild<QPushButton*>("commitIgnoreRun")){d->findChild<QLineEdit*>("commitIgnorePath")->setText("fixture.tmp");run->click();return;}
            if(auto *status=d->findChild<QLabel*>("commitIgnoreStatus")){auto *rule=d->findChild<QLabel*>("commitIgnoreRule");ignoreOk=status->text().contains(QStringLiteral("被忽略"))&&rule&&rule->text().contains(".gitignore")&&rule->text().contains("*.tmp");++stage;d->reject();return;}
            d->reject();
        });
        timer.start();window.fileOperation_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!window.active_,30000);QVERIFY(stashOk&&conflictOk);
        window.commitIgnore_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==5&&!window.active_,30000);QVERIFY(ignoreOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);QVERIFY(read(".git/refs/stash").isEmpty());
    }

    void recoveryLiveReopenAndExternalAbortObserved_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void recoveryLiveReopenAndExternalAbortObserved(){
        QFETCH(QString,format);const int width=format=="sha256"?64:40;
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(git({"switch","-c","replay"}));
        QVERIFY(write("focus.txt","replay\nkeep\n"));QVERIFY(git({"commit","-qam","replay"}));
        QVERIFY(git({"switch","main"}));QVERIFY(write("focus.txt","target\nkeep\n"));QVERIFY(git({"commit","-qam","target"}));
        QVERIFY(git({"switch","replay"}));QVERIFY(!git({"rebase","--merge","main"}));QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());
        const auto before=read(".git/index"),work=read("focus.txt"),head=read(".git/HEAD");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        bool summary=false,details=false,ended=false,failed=false,timedOut=false,capturedSummary=false,capturedDetails=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){QTimer::singleShot(0,d,&QDialog::reject);return;}
            if(auto *status=d->findChild<QLabel*>("recoveryLiveStatus")){
                auto *view=d->findChild<QPushButton*>("recoveryLiveView");
                if(stage==0){
                    summary=view&&view->isEnabled()&&status->text().contains(QStringLiteral("第 1 / 1 步"))&&window.pages_->currentWidget()==window.recoveryPage_;
                    if(summary)capturedSummary=captureCommonFixture(d,"GD-202-reopen");
                    if(!summary||!capturedSummary){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                    ++stage;QTimer::singleShot(0,view,&QPushButton::click);return;
                }
                if(stage==1||stage==3)return; // already queued next action
                auto *later=d->findChild<QPushButton*>("recoveryLiveLater");
                ended=stage==2&&later&&view&&!view->isEnabled()&&status->text().contains(QStringLiteral("未检测到变基"));
                if(!ended){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                ++stage;QTimer::singleShot(0,later,&QPushButton::click);return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows")){
                if(stage==2)return; // named close already queued
                auto *close=d->findChild<QPushButton*>("recoveryLiveClose");
                details=stage==1&&close&&window.pages_->currentWidget()==window.recoveryPage_&&rows->rowCount()==1&&rows->columnCount()==4&&rows->item(0,0)&&rows->item(0,0)->text()=="focus.txt";
                auto *copy=d->findChild<QPushButton*>("recoveryLiveCopyOid");
                const QList<QByteArray> expected{QByteArray("head\nkeep\n"),QByteArray("target\nkeep\n"),QByteArray("replay\nkeep\n")};
                for(int col=1;details&&col<4;++col){const auto data=expected[col-1];auto bytes=QByteArray("blob ")+QByteArray::number(data.size())+'\0'+data;
                    const auto oid=QString::fromLatin1(QCryptographicHash::hash(bytes,format=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex());
                    auto *cell=rows->item(0,col);rows->setCurrentCell(0,col);details=copy&&cell&&cell->text()==oid&&cell->text().size()==width&&cell->toolTip()==oid&&copy->isEnabled();
                    if(details){copy->click();details=QApplication::clipboard()->text()==oid;}}
                rows->setCurrentCell(0,0);details&=copy&&!copy->isEnabled();
                if(details)capturedDetails=captureCommonFixture(d,"GD-203-paused");
                if(!details||!capturedDetails){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}
                ++stage;QTimer::singleShot(0,close,&QPushButton::click);return;
            }
            failed=true;QTimer::singleShot(0,d,&QDialog::reject);
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{timedOut=true;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))QTimer::singleShot(0,d,&QDialog::reject);});
        timer.start();watchdog.start(30000);window.core_.start();
        QTRY_VERIFY2_WITH_TIMEOUT((stage==2||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),
            qPrintable(QStringLiteral("automatic recovery stage=%1 repo=%2 active=%3 pending=%4 status=%5").arg(stage).arg(window.hasRepo_).arg(bool(window.active_)).arg(window.recoveryAutoPending_).arg(window.status_->text())),30000);
        watchdog.stop();QVERIFY(!failed&&!timedOut&&summary&&details&&capturedSummary&&capturedDetails&&window.hasRepo_);QVERIFY(!window.recoveryAutoPending_);QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/HEAD"),head);
        QVERIFY(git({"rebase","--abort"}));const auto after=read(".git/index"),afterWork=read("focus.txt"),afterHead=read(".git/HEAD");
        watchdog.start(30000);window.recoveryLive_->click();QTRY_VERIFY_WITH_TIMEOUT((stage==3||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),30000);
        watchdog.stop();timer.stop();QVERIFY(!failed&&!timedOut&&ended);QCOMPARE(read(".git/index"),after);QCOMPARE(read("focus.txt"),afterWork);QCOMPARE(read(".git/HEAD"),afterHead);
    }

#if defined(Q_OS_UNIX)
    // Actual GD208 source-build risk and result capture, never a fabricated
    // typed result. Only the disposable test fixture executes native abort.
    void rebaseAbortActualRiskAndExternalReadback_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void rebaseAbortActualRiskAndExternalReadback(){
        QFETCH(QString,format);
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(write("other.txt","base\n",true));QVERIFY(git({"add","other.txt"}));QVERIFY(git({"commit","-qm","second source file"}));
        QVERIFY(git({"switch","-c","abort-feature"}));QVERIFY(write("focus.txt","feature focus\n"));QVERIFY(write("other.txt","feature other\n"));QVERIFY(git({"commit","-qam","feature"}));
        const auto old=read(".git/refs/heads/abort-feature");QVERIFY(git({"switch","main"}));QVERIFY(write("focus.txt","target focus\n"));QVERIFY(write("other.txt","target other\n"));QVERIFY(git({"commit","-qam","target"}));
        QVERIFY(git({"switch","abort-feature"}));QVERIFY(!git({"rebase","--merge","main"}));QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());
        QVERIFY(write("focus.txt","actual unsaved conflict draft\n"));QVERIFY(write("keep.txt","untracked survives\n",true));
        const auto beforeIndex=read(".git/index"),beforeHead=read(".git/HEAD"),beforeFocus=read("focus.txt"),beforeOther=read("other.txt"),beforeKeep=read("keep.txt"),beforeBranchLog=read(".git/logs/refs/heads/abort-feature"),beforeHeadLog=read(".git/logs/HEAD");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;
        enum Phase{Opening,Risk,ActiveChoice,ActiveResult,AbortChoice,AbortResult,Done};Phase phase=Opening;
        bool autoClosed=false,riskOk=false,activeOk=false,resultOk=false,riskCapture=false,resultCapture=false,failed=false,timedOut=false;
        QTimer timer;timer.setInterval(15);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){postModal(d,"reject");return;}
            const auto fail=[&](const QString &why){qWarning().noquote()<<"GD208 real fixture:" << why << fixtureModalState(w,phase);failed=true;postModal(d,"reject");};
            if(phase==Opening){if(auto *later=d->findChild<QPushButton*>("recoveryLiveLater")){autoClosed=true;postModal(later,"click");}else fail("unexpected opening modal");return;}
            if(phase==Risk){
                auto *paths=d->findChild<QListWidget*>("rebaseAbortRiskPaths"),*untracked=d->findChild<QListWidget*>("rebaseAbortUntracked");
                auto *header=d->findChild<QLabel*>("rebaseAbortRiskHeader"),*notice=d->findChild<QLabel*>("rebaseAbortRiskNotice");auto *cancel=d->findChild<QPushButton*>("rebaseAbortRiskCancel");
                if(!paths||!untracked||!header||!notice||!cancel){fail("actual risk dialog not found");return;}
                QStringList observed;for(int i=0;i<paths->count();++i)observed<<paths->item(i)->text();
                riskOk=observed==QStringList({"focus.txt","other.txt"})&&untracked->count()==1&&untracked->item(0)->text()=="keep.txt"&&header->text().contains(QString::fromUtf8(old).trimmed())&&header->text().contains("refs/heads/abort-feature")&&notice->text().contains(tr("没有另存草稿"))&&cancel->isDefault()&&w.rebaseAbortReceipt_.receipt_id().size()==32&&!w.rebaseAbortReceipt_.draft_backup_created()&&!w.rebaseAbortReceipt_.write_allowed();
                if(!riskOk){fail("actual risk evidence or default cancel mismatch");return;}
                riskCapture=captureCommonFixture(d,QStringLiteral("GD-208-%1-actual-risk").arg(format));phase=ActiveChoice;postModal(cancel,"click");return;
            }
            if(phase==ActiveChoice||phase==AbortChoice){
                if(auto *choose=d->findChild<QPushButton*>("rebaseAbortReviewNow")){phase=phase==ActiveChoice?ActiveResult:AbortResult;postModal(choose,"click");return;}
                // The previous dialog may still be closing.
                if(d->objectName()=="rebaseAbortRiskDialog"||d->objectName()=="rebaseAbortNotYet")return;
                fail("actual review selection absent");return;
            }
            if(phase==ActiveResult){if(d->objectName()=="rebaseAbortNotYet"){auto *box=qobject_cast<QMessageBox*>(d);activeOk=box&&box->text().contains(tr("没有中止成功结论"));phase=AbortChoice;postModal(d,"reject");return;}if(d->findChild<QPushButton*>("rebaseAbortReviewNow"))return;fail("active sequence falsely reported terminal");return;}
            if(phase==AbortResult){
                auto *head=d->findChild<QLabel*>("rebaseAbortResultHead"),*status=d->findChild<QLabel*>("rebaseAbortResultStatus"),*notice=d->findChild<QLabel*>("rebaseAbortResultNotice");
                auto *remaining=d->findChild<QListWidget*>("rebaseAbortRemainingPaths");auto *close=d->findChild<QPushButton*>("rebaseAbortResultClose");
                if(!head||!status||!notice||!remaining||!close){if(d->findChild<QPushButton*>("rebaseAbortReviewNow"))return;fail("actual terminal result dialog absent");return;}
                const bool exactHead=head->text().contains(QString::fromUtf8(old).trimmed())&&head->text().contains("refs/heads/abort-feature");
                const bool exactStatus=status->text().contains(tr("索引与跟踪文件均核对"));
                const bool exactRemaining=remaining->count()==1&&remaining->item(0)->text()=="keep.txt";
                // The result notice now distinguishes independently verified
                // backup from the risk dialog's original no-backup wording.
                const bool noBackup=notice->text()==tr("没有已核验的另存草稿；没有自动执行中止。")&&!w.rebaseAbortReceipt_.draft_backup_created()&&!w.rebaseAbortReceipt_.write_allowed();
                const bool closeDefault=close->isDefault();
                resultOk=exactHead&&exactStatus&&exactRemaining&&noBackup&&closeDefault;
                if(!resultOk){fail(QStringLiteral("actual restored evidence mismatch head=%1 status=%2 remaining=%3 noBackup=%4 defaultClose=%5").arg(exactHead).arg(exactStatus).arg(exactRemaining).arg(noBackup).arg(closeDefault));return;}
                resultCapture=captureCommonFixture(d,QStringLiteral("GD-208-%1-actual-abort-result").arg(format));phase=Done;postModal(close,"click");return;
            }
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&w,[&]{timedOut=true;unwindFixtureModals();});
        timer.start();watchdog.start(45000);w.core_.start();
        QTRY_VERIFY2_WITH_TIMEOUT((autoClosed||failed||timedOut)&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget(),qPrintable(fixtureModalState(w,phase)),30000);
        QVERIFY(!failed&&!timedOut);QCOMPARE(QString::fromStdString(w.repo_.object_format()),format);
        auto *entry=w.findChild<QPushButton*>("rebaseAbortRecoveryEntry");QVERIFY(entry&&entry->isVisible()&&entry->isEnabled()&&w.pages_->currentWidget()==w.recoveryPage_);
        watchdog.start(45000);phase=Risk;entry->click();QTRY_VERIFY2_WITH_TIMEOUT((phase==ActiveChoice||failed||timedOut)&&!w.active_&&!QApplication::activeModalWidget(),qPrintable(fixtureModalState(w,phase)),30000);QVERIFY(!failed&&!timedOut&&riskOk&&riskCapture);
        QCOMPARE(read(".git/index"),beforeIndex);QCOMPARE(read(".git/HEAD"),beforeHead);QCOMPARE(read("focus.txt"),beforeFocus);QCOMPARE(read("other.txt"),beforeOther);QCOMPARE(read("keep.txt"),beforeKeep);QCOMPARE(read(".git/logs/HEAD"),beforeHeadLog);QCOMPARE(read(".git/logs/refs/heads/abort-feature"),beforeBranchLog);QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());
        watchdog.start(45000);entry->click();QTRY_VERIFY2_WITH_TIMEOUT((phase==AbortChoice||failed||timedOut)&&!w.active_&&!QApplication::activeModalWidget(),qPrintable(fixtureModalState(w,phase)),30000);QVERIFY(!failed&&!timedOut&&activeOk);
        QCOMPARE(read(".git/index"),beforeIndex);QCOMPARE(read(".git/HEAD"),beforeHead);QCOMPARE(read("focus.txt"),beforeFocus);QCOMPARE(read(".git/logs/HEAD"),beforeHeadLog);
        // Only the test fixture performs actual external abort, not the UI.
        QVERIFY(git({"rebase","--abort"}));QVERIFY(!QFileInfo(QDir(root_).filePath(".git/rebase-merge")).exists());QCOMPARE(read(".git/refs/heads/abort-feature"),old);QCOMPARE(read("focus.txt"),QByteArray("feature focus\n"));QCOMPARE(read("other.txt"),QByteArray("feature other\n"));QCOMPARE(read("keep.txt"),beforeKeep);
        const auto afterIndex=read(".git/index"),afterHead=read(".git/HEAD"),afterHeadLog=read(".git/logs/HEAD"),afterBranchLog=read(".git/logs/refs/heads/abort-feature");
        watchdog.start(45000);entry->click();QTRY_VERIFY2_WITH_TIMEOUT((phase==Done||failed||timedOut)&&!w.active_&&!QApplication::activeModalWidget(),qPrintable(fixtureModalState(w,phase)),30000);
        timer.stop();watchdog.stop();QVERIFY(!failed&&!timedOut&&resultOk&&resultCapture);
        QCOMPARE(read(".git/index"),afterIndex);QCOMPARE(read(".git/HEAD"),afterHead);QCOMPARE(read(".git/logs/HEAD"),afterHeadLog);QCOMPARE(read(".git/logs/refs/heads/abort-feature"),afterBranchLog);QCOMPARE(read("focus.txt"),QByteArray("feature focus\n"));QCOMPARE(read("other.txt"),QByteArray("feature other\n"));QCOMPARE(read("keep.txt"),beforeKeep);
    }

#endif

    void pinnedFlow05FourStepActualRecovery_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow05FourStepActualRecovery(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict native rebase fixture requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);root_+=QStringLiteral("-flow05");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const QByteArray draft="batch: 800\nother: keep\n",replay("replay\0whole\0workbook",21),automatic="automatic replay change retained\n";const auto source=root_;
        auto native=[&](const QStringList &args,QByteArray *out=nullptr){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("GIT_EDITOR","true");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(source);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit||p.exitCode()!=0)return false;if(out)*out=p.readAllStandardOutput();return true;};
        auto gitBytes=[&](const QStringList &args){QByteArray b;return native(args,&b)?b:QByteArray{};};auto oid=[&](const QString &name){return QString::fromLatin1(gitBytes({"rev-parse",name}).trimmed());};
        auto seal=[&]{QMap<QString,QByteArray> out;QDirIterator it(root_,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(root_).relativeFilePath(p),f.readAll());}return out;};
        QVERIFY(native({"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(native({"config","core.autocrlf","false"}));QVERIFY(native({"config","core.ignorecase","false"}));QVERIFY(native({"config","core.filemode","true"}));
        QVERIFY(write("application.yml","batch: 200\nother: keep\n"));QVERIFY(write("report.bin",QByteArray("base\0binary",11)));QVERIFY(write("automatic.txt","base automatic\n"));for(const auto *n:{"step1.txt","step3.txt","step4.txt"})QVERIFY(write(n,"base\n"));QVERIFY(native({"add","."}));QVERIFY(native({"commit","-qm","base"}));const auto base=oid("HEAD");QVERIFY(native({"branch","replay"}));
        QVERIFY(write("application.yml","batch: 500\nother: keep\n"));QVERIFY(write("report.bin",QByteArray("target\0whole\0workbook",21)));QVERIFY(native({"commit","-qam","onto"}));const auto onto=oid("HEAD");QVERIFY(native({"switch","replay"}));QVERIFY(write("step1.txt","step one\n"));QVERIFY(native({"commit","-qam","step one"}));
        QVERIFY(write("application.yml","batch: 1000\nother: keep\n"));QVERIFY(write("report.bin",replay));QVERIFY(write("automatic.txt",automatic));QVERIFY(native({"commit","-qam","step two batch workbook automatic"}));const auto stopped=oid("HEAD");QVERIFY(write("step3.txt","step three\n"));QVERIFY(native({"commit","-qam","step three"}));QVERIFY(write("step4.txt","step four\n"));QVERIFY(native({"commit","-qam","step four"}));const auto original=oid("HEAD");QVERIFY(native({"update-ref","refs/remotes/origin/replay",original}));QVERIFY(!native({"-c","merge.conflictStyle=diff3","rebase","--merge","main"}));const auto head=oid("HEAD");QCOMPARE(oid("REBASE_HEAD"),stopped);QVERIFY(head!=onto);const auto frozen=seal();const auto markers=read("application.yml");QVERIFY(!frozen.isEmpty()&&markers.contains("|||||||"));
        // Actual application close/reopen on the same paused fixture.
        {MainWindow first;first.show();first.gitPath_=git_;first.pendingOpen_=source;bool seen=false;QTimer t;t.setInterval(15);QElapsedTimer deadline;deadline.start();QString problem;connect(&t,&QTimer::timeout,&first,[&]{if(deadline.elapsed()>35000){problem="initial real reopen watchdog";unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||seen)return;auto *status=d->findChild<QLabel*>("recoveryLiveStatus");auto *later=d->findChild<QPushButton*>("recoveryLiveLater");if(status&&later){seen=status->text().contains(QStringLiteral("第 2 / 4 步"))&&status->text().contains(QStringLiteral("2 个未合并路径"))&&status->text().contains(stopped);if(!seen)problem="initial actual recovery status mismatch";postModal(later,"click");}});t.start();first.core_.start();QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(seen&&first.hasRepo_&&!first.active_&&!QApplication::activeModalWidget()),qPrintable(problem),40000);t.stop();QVERIFY2(problem.isEmpty()&&seen,qPrintable(problem));first.core_.closeSession();}QCOMPARE(seal(),frozen);
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=source;bool allOk=true;
        // One queued actual action per newly visible modal; bounded diagnostic
        // unwind is independent of a platform nested event loop. No matching
        // by a fabricated status or direct source write from the application.
        auto drive=[&](QObject *entry,int &phase,int done,const QString &name,auto handler){QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;deadline.start();QTimer driver;driver.setInterval(15);
            auto fail=[&](const QString &why){if(problem.isEmpty()){problem=name+": "+why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<problem;}allOk=false;unwindFixtureModals();};
            auto post=[&](QObject *o,const char *slot){if(!postModal(o,slot))fail("cannot queue actual modal action");};auto click=[&](QAbstractButton *b){if(!b||!b->isEnabled())fail("required actual control absent or disabled");else post(b,"click");};
            auto step=[&](int next,const char *action){qInfo().noquote()<<"FLOW05"<<name<<phase<<action;phase=next;};
            connect(&driver,&QTimer::timeout,&w,[&]{if(problem.isEmpty()&&deadline.elapsed()>95000)fail("modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;handler(d,fail,post,click,step);});
            driver.start();if(entry)QVERIFY(postModal(entry,"click"));else w.core_.start();QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==done&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),110000);driver.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(allOk);};
        auto recoveryPrompt=[&](QDialog *d,int count){auto *status=d->findChild<QLabel*>("recoveryLiveStatus");return status&&status->text().contains(QStringLiteral("第 2 / 4 步"))&&status->text().contains(QStringLiteral("%1 个未合并路径").arg(count))&&status->text().contains(stopped);};
        auto recoveryRows=[&](QDialog *d,int count){auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows");if(!rows||rows->rowCount()!=count)return static_cast<QTableWidget*>(nullptr);return rows;};
        int phase=0;drive(nullptr,phase,2,"reopen",[&](QDialog*d,auto fail,auto,auto click,auto step){if(phase==0&&recoveryPrompt(d,2)){if(!captureCommonFixture(d,"GD-202-actual-reopened-step-two")){fail("real reopen capture");return;}step(1,"view actual conflicts");click(d->findChild<QPushButton*>("recoveryLiveView"));return;}if(phase==1){auto *rows=recoveryRows(d,2);auto *cont=d->findChild<QPushButton*>("ordinaryRebaseStagedContinue");if(rows&&cont&&!cont->isEnabled()&&rows->item(0,0)->text()=="application.yml"&&rows->item(1,0)->text()=="report.bin"&&captureCommonFixture(d,"GD-203-actual-two-conflicts")){step(2,"close actual progress");click(d->findChild<QPushButton*>("recoveryLiveClose"));return;}}fail("unexpected actual reopening modal");});QVERIFY(allOk&&phase==2);QCOMPARE(seal(),frozen);
        auto *completion=w.findChild<QPushButton*>("rebaseCompletionButton");QVERIFY(completion);phase=0;drive(completion,phase,1,"capture-completion-receipt",[&](QDialog*d,auto fail,auto,auto click,auto step){auto *m=qobject_cast<QMessageBox*>(d);const auto &v=w.rebaseCompletionReceipt_;if(!m||m->objectName()!="rebaseCompletionCaptured"||v.original_oid()!=original.toStdString()||v.onto_oid()!=onto.toStdString()||v.old_base_oid()!=base.toStdString()||v.write_allowed()||v.receipt_id().size()!=32){fail("actual pre-continue receipt mismatch");return;}step(1,"captured original actual completion scope");click(m->button(QMessageBox::Close));});QVERIFY(allOk&&phase==1);QCOMPARE(seal(),frozen);
        QTemporaryDir textVault,binaryVault;QVERIFY(textVault.isValid()&&binaryVault.isValid());for(const auto &v:{textVault.path(),binaryVault.path()})QVERIFY(QFile::setPermissions(v,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));QMap<QString,QByteArray> beforeText,beforeBinary;QString candidate;QByteArray staleBytes=markers+"# external fixture edit\n";
        for(bool stale:{true,false}){phase=0;drive(w.recoveryLive_,phase,stale?4:7,stale?"stale-text":"actual-text",[&](QDialog*d,auto fail,auto post,auto click,auto step){
                if(phase==0&&recoveryPrompt(d,2)){step(1,"open exact two-conflict inventory");click(d->findChild<QPushButton*>("recoveryLiveView"));return;}
                if(phase==1){auto *rows=recoveryRows(d,2);if(rows&&rows->item(0,0)->text()=="application.yml"){rows->setCurrentCell(0,0);step(2,"select actual text path");click(d->findChild<QPushButton*>("recoveryLiveText"));return;}}
                if(phase==2){auto *lines=d->findChild<QTableWidget*>("textConflictSources");auto *choice=d->findChild<QComboBox*>("textConflictChoice");auto *edit=d->findChild<QTextEdit*>("textConflictDraft");auto *run=d->findChild<QPushButton*>("textConflictRun");if(lines&&choice&&edit&&run&&lines->item(0,1)&&lines->item(0,2)&&lines->item(0,3)&&lines->item(0,1)->text()=="batch: 200"&&lines->item(0,2)->text()=="batch: 500"&&lines->item(0,3)->text()=="batch: 1000"){
                    const int at=choice->findData(TEXT_CONFLICT_MANUAL);if(at<0){fail("manual candidate choice absent");return;}choice->setCurrentIndex(at);edit->setPlainText(QString::fromUtf8(draft));if(!run->isEnabled()||seal()!=frozen){fail("actual text editor source scope mismatch");return;}
                    if(stale){if(!write("application.yml",staleBytes)){fail("external fixture edit failed");return;}}else if(!captureCommonFixture(d,"GD-204-actual-numeric-800-draft")){fail("actual numeric draft capture");return;}step(3,"validate actual selected private draft");click(run);return;}}
                if(phase==3&&stale){auto *retained=d->findChild<QTextEdit*>("textConflictRetainedDraft");if(retained&&retained->isReadOnly()&&retained->toPlainText()==QString::fromUtf8(draft)&&read("application.yml")==staleBytes&&read(".git/index")==frozen.value(".git/index")){if(!captureCommonFixture(d,"GD-204-actual-stale-draft-retained")){fail("stale draft capture");return;}step(4,"old selected binding refused");post(d,"reject");return;}}
                if(phase==3&&!stale){auto *status=d->findChild<QLabel*>("textConflictStatus");auto *go=d->findChild<QPushButton*>("textConflictActualManual");if(status&&go&&status->text().contains(QStringLiteral("2 → 1"))&&status->text().contains(QStringLiteral("实际仓库仍未解决"))&&seal()==frozen){if(!write("application.yml",draft)){fail("external fixture exact draft save failed");return;}beforeText=seal();step(4,"external exact draft saved; actual index review");click(go);return;}}
                if(phase==4&&!stale){auto *vault=d->findChild<QLineEdit*>("ordinaryManualConflictVault");auto *consent=d->findChild<QCheckBox*>("ordinaryManualConflictBackupConsent");auto *go=d->findChild<QPushButton*>("ordinaryManualConflictBackupRun");const auto &v=w.ordinaryManualConflictReview_;if(vault&&consent&&go&&v.live_exact()&&v.new_blob_required()&&v.conflicts_before()==2&&v.conflicts_after()==1&&seal()==beforeText){candidate=QString::fromStdString(v.candidate_oid());if(!consent->isChecked()&&!go->isEnabled()&&captureCommonFixture(d,"GD-204-actual-exact-workfile-index-review")){vault->setText(textVault.path());consent->setChecked(true);step(5,"independent raw text/index backup");click(go);return;}}}
                if(phase==5&&!stale){auto *object=d->findChild<QCheckBox*>("ordinaryManualConflictNewBlobConsent");auto *index=d->findChild<QCheckBox*>("ordinaryManualConflictIndexConsent");auto *go=d->findChild<QPushButton*>("ordinaryManualConflictConfirmRun");if(object&&index&&go&&!go->isEnabled()&&!object->isChecked()&&!index->isChecked()&&seal()==beforeText){object->setChecked(true);if(go->isEnabled()){fail("source index consent not independent");return;}index->setChecked(true);step(6,"actual one new object and exact index CAS");click(go);return;}}
                if(phase==6&&!stale){auto *status=d->findChild<QLabel*>("ordinaryManualConflictStatus");if(status&&status->text().contains(QStringLiteral("剩余 1 个冲突"))&&status->text().contains(QStringLiteral("实际发布并读回"))&&read("application.yml")==draft&&gitBytes({"show",":application.yml"})==draft){step(7,"actual text index readback");post(d,"reject");return;}}
                fail("unexpected actual text conflict modal");});QVERIFY(allOk&&phase==(stale?4:7));if(stale){QCOMPARE(read("application.yml"),staleBytes);QVERIFY(write("application.yml",markers));QCOMPARE(seal(),frozen);}}
        auto actualText=seal(),expectedText=beforeText;const auto objectPath=".git/objects/"+candidate.left(2)+"/"+candidate.mid(2);QVERIFY(!expectedText.contains(objectPath)&&!actualText.take(objectPath).isEmpty());QVERIFY(actualText.take(".git/index")!=expectedText.take(".git/index"));QCOMPARE(actualText,expectedText);QCOMPARE(gitBytes({"show",":application.yml"}),draft);
        phase=0;drive(w.recoveryLive_,phase,8,"actual-binary",[&](QDialog*d,auto fail,auto post,auto click,auto step){
            if(phase==0&&recoveryPrompt(d,1)){step(1,"open real one-conflict inventory");click(d->findChild<QPushButton*>("recoveryLiveView"));return;}
            if(phase==1){auto *rows=recoveryRows(d,1);if(rows&&rows->item(0,0)->text()=="report.bin"&&captureCommonFixture(d,"GD-203-actual-one-conflict")){rows->setCurrentCell(0,0);step(2,"select exact binary path");click(d->findChild<QPushButton*>("recoveryLiveWhole"));return;}}
            if(phase==2){auto *stages=d->findChild<QTableWidget*>("binaryConflictStages");auto *choice=d->findChild<QComboBox*>("binaryConflictChoice");auto *go=d->findChild<QPushButton*>("binaryConflictRun");if(stages&&choice&&go&&stages->rowCount()==3&&stages->item(2,4)->text()==QString::fromLatin1(QCryptographicHash::hash(replay,QCryptographicHash::Sha256).toHex())){const int at=choice->findData(BINARY_CONFLICT_STAGE3);if(at<0){fail("missing actual stage3 choice");return;}choice->setCurrentIndex(at);step(3,"private whole Stage3 proof");click(go);return;}}
            if(phase==3){auto *selection=d->findChild<QLabel*>("binaryConflictSelected");auto *status=d->findChild<QLabel*>("binaryConflictStatus");auto *go=d->findChild<QPushButton*>("binaryConflictActualIndex");if(selection&&status&&go&&selection->text().contains("Stage 3")&&status->text().contains(QStringLiteral("1 → 0"))&&captureCommonFixture(d,"GD-205-actual-whole-replay-candidate")){if(!write("report.bin",replay)){fail("external exact binary fixture save failed");return;}beforeBinary=seal();step(4,"external exact binary saved; actual index review");click(go);return;}}
            if(phase==4){auto *m=qobject_cast<QMessageBox*>(d);if(m&&m->text().contains("report.bin")&&m->text().contains(QStringLiteral("已在外部处理"))&&m->defaultButton()==m->button(QMessageBox::Cancel)){step(5,"actual binary scope consent");click(m->button(QMessageBox::Yes));return;}}
            if(phase==5){auto *vault=d->findChild<QLineEdit*>("ordinaryConflictIndexVault");auto *consent=d->findChild<QCheckBox*>("ordinaryConflictIndexBackupConsent");auto *go=d->findChild<QPushButton*>("ordinaryConflictIndexBackupRun");if(vault&&consent&&go&&w.ordinaryConflictIndexReview_.live_exact()&&w.ordinaryConflictIndexReview_.candidate_verified()&&seal()==beforeBinary){vault->setText(binaryVault.path());consent->setChecked(true);step(6,"independent binary index backup");click(go);return;}}
            if(phase==6){auto *consent=d->findChild<QCheckBox*>("ordinaryConflictIndexConfirmConsent");auto *go=d->findChild<QPushButton*>("ordinaryConflictIndexConfirmRun");if(consent&&go&&w.ordinaryConflictIndexBackup_.independently_verified()&&seal()==beforeBinary){consent->setChecked(true);step(7,"confirm one actual binary index CAS");click(go);return;}}
            if(phase==7){auto *status=d->findChild<QLabel*>("ordinaryConflictIndexStatus");if(status&&status->text().contains(QStringLiteral("尚余 0 个未合并路径"))&&status->text().contains(QStringLiteral("未继续变基"))&&gitBytes({"show",":report.bin"})==replay&&read("report.bin")==replay&&captureCommonFixture(d,"GD-205-actual-binary-zero-conflicts-readback")){step(8,"actual binary index readback");post(d,"reject");return;}}
            fail("unexpected actual whole binary modal");});QVERIFY(allOk&&phase==8);
        auto actualBinary=seal(),expectedBinary=beforeBinary;QVERIFY(actualBinary.take(".git/index")!=expectedBinary.take(".git/index"));QCOMPARE(actualBinary,expectedBinary);QCOMPARE(gitBytes({"show",":report.bin"}),replay);QCOMPARE(gitBytes({"show",":automatic.txt"}),automatic);const auto stagedBefore=seal();
        phase=0;drive(w.recoveryLive_,phase,3,"continue-readiness",[&](QDialog*d,auto fail,auto post,auto click,auto step){if(phase==0&&recoveryPrompt(d,0)){step(1,"open real zero-conflict inventory");click(d->findChild<QPushButton*>("recoveryLiveView"));return;}if(phase==1){auto *rows=recoveryRows(d,0);auto *cont=d->findChild<QPushButton*>("ordinaryRebaseContinue");auto *go=d->findChild<QPushButton*>("ordinaryRebaseStagedContinue");if(rows&&cont&&!cont->isEnabled()&&go&&go->isEnabled()&&captureCommonFixture(d,"GD-203-actual-zero-conflicts")){step(2,"read all staged paths before external continue");click(go);return;}}
            if(phase==2){auto *table=d->findChild<QTableWidget*>("rebaseStagedContinueRows");auto *status=d->findChild<QLabel*>("rebaseStagedContinueStatus");if(table&&status&&table->rowCount()==3&&table->item(0,0)->text()=="application.yml"&&table->item(1,0)->text()=="automatic.txt"&&table->item(2,0)->text()=="report.bin"&&status->text().contains(QStringLiteral("剩余 2 个重放提交"))&&seal()==stagedBefore&&captureCommonFixture(d,"GD-206-actual-three-staged-path-readiness")){step(3,"actual full staged inventory verified, no app continue");post(d,"reject");return;}}fail("unexpected actual continue readiness modal");});QVERIFY(allOk&&phase==3);QCOMPARE(seal(),stagedBefore);
        // The product deliberately offers no real multi-step continue. Only
        // this generated fixture actor now performs the actual native action.
        QVERIFY(native({"rebase","--continue"}));const auto newTip=oid("HEAD");QVERIFY(!QFileInfo::exists(QDir(source).filePath(".git/rebase-merge")));QCOMPARE(gitBytes({"rev-list","--count",onto+".."+newTip}),QByteArray("4\n"));QCOMPARE(oid("refs/remotes/origin/replay"),original);QCOMPARE(read("application.yml"),draft);QCOMPARE(read("report.bin"),replay);const auto finalBefore=seal();w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(w.repo_.head_oid(),newTip.toStdString());
        phase=0;drive(completion,phase,2,"actual-completion",[&](QDialog*d,auto fail,auto post,auto click,auto step){if(phase==0){auto *go=d->findChild<QAbstractButton*>("rebaseCompletionReviewChoice");if(go){step(1,"recheck retained actual receipt");click(go);return;}}if(phase==1){auto *rows=d->findChild<QTableWidget*>("rebaseCompletionPairs");auto *diff=d->findChild<QTextEdit*>("rebaseCompletionDiff");if(rows&&diff&&rows->rowCount()==4){int changed=-1;for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)->text()==stopped&&rows->item(i,2)->text()==QStringLiteral("补丁内容调整"))changed=i;if(changed>=0&&!rows->item(changed,1)->text().isEmpty()){rows->setCurrentCell(changed,0);const auto text=diff->toPlainText();if(text.contains("application.yml")&&text.contains("report.bin")&&text.contains(QStringLiteral("实际补丁差异"))&&seal()==finalBefore&&captureCommonFixture(d,"GD-209-actual-four-pair-completed-mapping")){step(2,"actual changed commit and files mapped");post(d,"reject");return;}}}}fail("actual completion mapping mismatch");});QVERIFY(allOk&&phase==2);QCOMPARE(seal(),finalBefore);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.patchRangeButton_->isEnabled(),30000);phase=0;drive(w.patchRangeButton_,phase,4,"actual-patch-range",[&](QDialog*d,auto fail,auto post,auto click,auto step){if(phase==0){if(auto *input=qobject_cast<QInputDialog*>(d)){input->setTextValue(QStringList{base,original,onto,newTip}.join('\n'));step(1,"actual exact old/new ranges");post(input,"accept");return;}}
            if(phase==1&&d->windowTitle()==QStringLiteral("两轮补丁范围结果")){auto *table=d->findChild<QTableWidget*>();if(table&&table->rowCount()==4){int changed=-1;for(int i=0;i<table->rowCount();++i)if(table->item(i,1)->text().contains(stopped)&&table->item(i,3)->text()=="!")changed=i;if(changed>=0){table->setCurrentCell(changed,0);for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("展开内容变化")&&b->isEnabled()){step(2,"expand actual changed patch pair");click(b);return;}}}}
            if(phase==2&&d->windowTitle()==QStringLiteral("两侧补丁之间的差异")){auto *diff=d->findChild<QTextEdit*>();if(diff&&diff->isReadOnly()&&!diff->toPlainText().isEmpty()&&seal()==finalBefore&&captureCommonFixture(d,"GD-069-actual-expanded-changed-patch")){step(3,"actual changed patch readback");post(d,"reject");return;}}if(phase==3&&d->windowTitle()==QStringLiteral("两轮补丁范围结果")){step(4,"close actual comparison");post(d,"reject");return;}fail("actual range-diff changed pair mismatch");});QVERIFY(allOk&&phase==4);QCOMPARE(seal(),finalBefore);QCOMPARE(oid("refs/remotes/origin/replay"),original);
#endif
    }

    void recoveryLiveTextManualCandidateActualMarkers(){
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(write("focus.txt","batch: 200\nother: keep\n"));QVERIFY(git({"commit","-qam","base text"}));
        QVERIFY(git({"switch","-c","text-replay"}));QVERIFY(write("focus.txt","batch: 1000\nother: keep\n"));QVERIFY(git({"commit","-qam","text replay"}));
        QVERIFY(git({"switch","main"}));QVERIFY(write("focus.txt","batch: 500\nother: keep\n"));QVERIFY(git({"commit","-qam","text target"}));
        QVERIFY(git({"switch","text-replay"}));QVERIFY(!git({"-c","merge.conflictStyle=diff3","rebase","--merge","main"}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt"),config=read(".git/config");MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        int stage=0;bool observed=false,verified=false,captured=false,failed=false,timedOut=false;QPointer<QDialog> draftDialog;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){postModal(d,"reject");return;}
            const auto fail=[&]{failed=true;postModal(d,"reject");};
            if(auto *view=d->findChild<QPushButton*>("recoveryLiveView")){
                if(stage==0){if(!view->isEnabled()){fail();return;}stage=1;postModal(view,"click");}return;}
            if(auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows")){
                if(stage==1){rows->setCurrentCell(0,0);auto *text=d->findChild<QPushButton*>("recoveryLiveText");if(!text||!text->isEnabled()){fail();return;}stage=2;postModal(text,"click");}return;}
            if(auto *blocks=d->findChild<QTableWidget*>("textConflictBlocks")){
                auto *lines=d->findChild<QTableWidget*>("textConflictSources");auto *status=d->findChild<QLabel*>("textConflictStatus");
                if(stage==2){
                    observed=blocks->rowCount()==1&&blocks->item(0,1)&&blocks->item(0,1)->text()!=QStringLiteral("无")&&lines&&lines->item(0,1)&&lines->item(0,2)&&lines->item(0,3)&&lines->item(0,1)->text()=="batch: 200"&&lines->item(0,2)->text()=="batch: 500"&&lines->item(0,3)->text()=="batch: 1000";
                    auto *choice=d->findChild<QComboBox*>("textConflictChoice");auto *edit=d->findChild<QTextEdit*>("textConflictDraft");auto *run=d->findChild<QPushButton*>("textConflictRun");
                    if(!observed||!choice||!edit||!run){fail();return;}
                    choice->setCurrentIndex(choice->findData(gitdock::v1::TEXT_CONFLICT_MANUAL));edit->setPlainText("batch: 800\nother: keep\n");
                    if(!run->isEnabled()||!captureCommonFixture(d,"GD-204-private-draft")){fail();return;}captured=true;draftDialog=d;stage=3;postModal(run,"click");
                }else if(stage==3){
                    if(draftDialog==d)return; // earlier modal is still closing after queued validation
                    auto *close=d->findChild<QPushButton*>("textConflictClose");verified=status&&status->text().contains(QStringLiteral("1 → 0"))&&status->text().contains(QStringLiteral("实际仓库仍未解决"));
                    if(!verified||!close){fail();return;}stage=4;postModal(close,"click");}
                return;
            }
            fail();
        });QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{timedOut=true;unwindFixtureModals();});watchdog.start(30000);timer.start();window.core_.start();
#ifdef Q_OS_WIN
        QTRY_VERIFY_WITH_TIMEOUT((stage==2||failed||timedOut)&&window.hasRepo_&&!window.active_&&!QApplication::activeModalWidget(),35000);timer.stop();watchdog.stop();
        QVERIFY(!failed&&!timedOut&&window.status_->text().contains(QStringLiteral("暂不支持")));QVERIFY(!observed&&!verified);
#else
        QTRY_VERIFY2_WITH_TIMEOUT((stage==4||failed||timedOut)&&window.hasRepo_&&!window.active_&&!QApplication::activeModalWidget(),qPrintable(fixtureModalState(window,stage)),35000);timer.stop();watchdog.stop();QVERIFY2(!failed&&!timedOut&&observed&&verified&&captured,qPrintable(fixtureModalState(window,stage)));
#endif
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/config"),config);
    }

    void recoveryLiveBinaryWholeStagePrivateProof_data(){QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);}
    void recoveryLiveBinaryWholeStagePrivateProof(){
        QFETCH(QString,format);
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(write("whole.bin",QByteArray("base\0blob",9)));
        QVERIFY(git({"add","whole.bin"}));QVERIFY(git({"commit","-qm","binary base"}));QVERIFY(git({"switch","-c","binary-replay"}));
        const QByteArray replay("replay\0entire",13);QVERIFY(write("whole.bin",replay));QVERIFY(git({"commit","-qam","binary replay"}));
        QVERIFY(git({"switch","main"}));QVERIFY(write("whole.bin",QByteArray("target\0whole",12)));QVERIFY(git({"commit","-qam","binary target"}));
        QVERIFY(git({"switch","binary-replay"}));QVERIFY(!git({"rebase","--merge","main"}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),work=read("whole.bin"),config=read(".git/config");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        int stage=0;bool observed=false,proof=false,failed=false,timedOut=false,captured=false;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){QTimer::singleShot(0,d,&QDialog::reject);return;}
            if(auto *b=d->findChild<QPushButton*>("recoveryLiveView")){
                if(stage==0&&b->isEnabled()){stage=1;QTimer::singleShot(0,b,&QPushButton::click);return;}
                if(stage==1)return;failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows")){if(stage==1){
                for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)->text()=="whole.bin")rows->setCurrentCell(i,0);
                auto *b=d->findChild<QPushButton*>("recoveryLiveWhole");if(b&&b->isEnabled()){stage=2;QTimer::singleShot(0,b,&QPushButton::click);}else{failed=true;QTimer::singleShot(0,d,&QDialog::reject);}
            }else if(stage!=2){failed=true;QTimer::singleShot(0,d,&QDialog::reject);}return;}
            if(auto *rows=d->findChild<QTableWidget*>("binaryConflictStages")){
                auto *label=d->findChild<QLabel*>("binaryConflictStatus");
                if(stage==2){observed=rows->rowCount()==3&&rows->columnCount()==6&&rows->item(2,3)&&rows->item(2,4)&&rows->item(2,5)&&rows->item(2,3)->text()==QString::number(replay.size())&&rows->item(2,4)->text().size()==64&&rows->item(2,5)->text().contains(QStringLiteral("二进制"));
                    auto *copy=d->findChild<QPushButton*>("binaryConflictCopyValue");const auto blob=QByteArray("blob ")+QByteArray::number(replay.size())+'\0'+replay;
                    const auto oid=QString::fromLatin1(QCryptographicHash::hash(blob,format=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex());
                    const auto sha=QString::fromLatin1(QCryptographicHash::hash(replay,QCryptographicHash::Sha256).toHex());
                    if(observed&&copy&&rows->item(2,2)){rows->setCurrentCell(2,2);observed=rows->item(2,2)->text()==oid&&rows->item(2,2)->toolTip()==oid&&copy->isEnabled();if(observed){copy->click();observed=QApplication::clipboard()->text()==oid;}
                        rows->setCurrentCell(2,4);observed&=rows->item(2,4)->text()==sha&&rows->item(2,4)->toolTip()==sha&&copy->isEnabled();if(observed){copy->click();observed=QApplication::clipboard()->text()==sha;}
                        rows->setCurrentCell(2,3);observed&=!copy->isEnabled();}else observed=false;
                    auto *pick=d->findChild<QComboBox*>("binaryConflictChoice");auto *run=d->findChild<QPushButton*>("binaryConflictRun");stage=3;
                    if(pick&&run){pick->setCurrentIndex(pick->findData(gitdock::v1::BINARY_CONFLICT_STAGE3));if(run->isEnabled()){if(observed)captured=captureCommonFixture(d,"GD-205-whole-choice");QTimer::singleShot(0,run,&QPushButton::click);}else{failed=true;QTimer::singleShot(0,d,&QDialog::reject);}}else{failed=true;QTimer::singleShot(0,d,&QDialog::reject);}
                }else if(stage==3){auto *selected=d->findChild<QLabel*>("binaryConflictSelected");
                    // An old modal can still be processing its queued run.
                    // Only consume the next verified proof's observed label.
                    if(!selected)return;
                    auto *close=d->findChild<QPushButton*>("binaryConflictClose");proof=label&&label->text().contains(QStringLiteral("1 → 0"))&&label->text().contains(QStringLiteral("实际仓库仍未解决"))&&selected->text().contains("Stage 3")&&close;
                    if(!proof){failed=true;QTimer::singleShot(0,d,&QDialog::reject);return;}stage=4;QTimer::singleShot(0,close,&QPushButton::click);
                }else if(stage!=4){failed=true;QTimer::singleShot(0,d,&QDialog::reject);}
                return;
            }
            failed=true;QTimer::singleShot(0,d,&QDialog::reject);
        });
        QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{timedOut=true;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))QTimer::singleShot(0,d,&QDialog::reject);});
        timer.start();watchdog.start(30000);window.core_.start();QTRY_VERIFY_WITH_TIMEOUT((stage==4||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),30000);timer.stop();watchdog.stop();
        QVERIFY(!failed&&!timedOut&&window.hasRepo_&&observed&&proof&&captured);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("whole.bin"),work);QCOMPARE(read(".git/config"),config);
    }

    void pinnedFlow06DraftBackupAndExternalScope_data(){
        QTest::addColumn<QString>("format");QTest::addColumn<QString>("operation");
        for(const auto *f:{"sha1","sha256"})for(const auto *op:{"skip","abort","occupied"})
            QTest::newRow(qPrintable(QString::fromLatin1(f)+"-"+op))<<QString::fromLatin1(f)<<QString::fromLatin1(op);
    }
    void pinnedFlow06DraftBackupAndExternalScope(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict native controlled draft backup requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        QFETCH(QString,format);QFETCH(QString,operation);root_+=QStringLiteral("-flow06");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const QByteArray draft="partially edited conflict draft\n",kept="independent untracked draft\n";const bool occupied=operation=="occupied",skip=operation=="skip";
        auto native=[&](const QStringList &args,QByteArray *out=nullptr){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("GIT_EDITOR","true");env.insert("HOME",temp_.path());env.insert("GIT_AUTHOR_DATE","2001-01-01T00:00:00Z");env.insert("GIT_COMMITTER_DATE","2001-01-01T00:00:00Z");p.setProcessEnvironment(env);p.setWorkingDirectory(root_);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit||p.exitCode()!=0)return false;if(out)*out=p.readAllStandardOutput();return true;};
        auto bytes=[&](const QStringList &args){QByteArray b;return native(args,&b)?b:QByteArray{};};auto oid=[&](const QString &n){return QString::fromLatin1(bytes({"rev-parse",n}).trimmed());};
        auto seal=[&](const QString &base){QMap<QString,QByteArray> out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),f.readAll());}return out;};
        QVERIFY(native({"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(native({"config","core.autocrlf","false"}));QVERIFY(native({"config","core.ignorecase","false"}));QVERIFY(native({"config","core.filemode","true"}));
        for(const auto *path:{"focus.txt","last.txt","automatic.txt"})QVERIFY(write(path,"base\n"));QVERIFY(native({"add","."}));QVERIFY(native({"commit","-qm","base"}));QVERIFY(native({"branch","replay"}));
        QVERIFY(write("focus.txt","target focus\n"));QVERIFY(write("last.txt","target last\n"));QVERIFY(native({"commit","-qam","target"}));const auto onto=oid("HEAD");QVERIFY(native({"switch","replay"}));
        QVERIFY(write("focus.txt","replay focus\n"));QVERIFY(write("automatic.txt","replay automatic\n"));QVERIFY(native({"commit","-qam","first conflicting replay"}));const auto stopped=oid("HEAD");QVERIFY(write("last.txt","replay last\n"));QVERIFY(native({"commit","-qam","second conflicting replay"}));const auto original=oid("HEAD");QVERIFY(native({"update-ref","refs/remotes/origin/replay",original}));QVERIFY(!native({"rebase","--merge","main"}));QCOMPARE(oid("REBASE_HEAD"),stopped);QCOMPARE(oid("HEAD"),onto);
        QVERIFY(write("focus.txt",draft));QVERIFY(write("keep.txt",kept));const auto frozen=seal(root_);QVERIFY(!frozen.isEmpty());
        QTemporaryDir external;QVERIFY(external.isValid());const auto vault=QFileInfo(external.path()).canonicalFilePath();QVERIFY(QFile::setPermissions(vault,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        if(occupied){QFile f(QDir(vault).filePath("existing"));QVERIFY(f.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(f.write("do not overwrite"),qint64(16));}
        const auto vaultBefore=seal(vault);MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;bool allOk=true;
        auto drive=[&](QObject *entry,int &phase,int done,const QString &name,auto handler){QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;deadline.start();QTimer driver;driver.setInterval(15);
            auto fail=[&](const QString &why){if(problem.isEmpty()){problem=name+": "+why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<problem;}allOk=false;unwindFixtureModals();};
            auto click=[&](QAbstractButton *b){if(!b||!b->isEnabled()||!postModal(b,"click"))fail("required actual control absent/disabled");};auto step=[&](int next){qInfo().noquote()<<"FLOW06"<<name<<phase<<"->"<<next;phase=next;};
            connect(&driver,&QTimer::timeout,&w,[&]{if(problem.isEmpty()&&deadline.elapsed()>90000)fail("modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;handler(d,fail,click,step);});
            driver.start();if(entry)QVERIFY(postModal(entry,"click"));else w.core_.start();QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==done&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),105000);driver.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(allOk);};
        auto progress=[&](QDialog *d,int n,const QString &current){auto *status=d->findChild<QLabel*>("recoveryLiveStatus");return status&&status->text().contains(QStringLiteral("第 %1 / 2 步").arg(n))&&status->text().contains(QStringLiteral("1 个未合并路径"))&&status->text().contains(current);};
        int phase=0;drive(nullptr,phase,2,"initial conflict",[&](QDialog*d,auto fail,auto click,auto step){if(phase==0&&progress(d,1,stopped)){step(1);click(d->findChild<QPushButton*>("recoveryLiveView"));return;}if(phase==1){auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows");auto *action=d->findChild<QPushButton*>("ordinaryRebaseSkip");if(rows&&rows->rowCount()==1&&rows->item(0,0)->text()=="focus.txt"&&action&&!action->isEnabled()&&captureCommonFixture(d,"GD-203-actual-paused-first-with-draft")){step(2);click(d->findChild<QPushButton*>("recoveryLiveClose"));return;}}fail("initial scope or native source skip guard mismatch");});QVERIFY(allOk&&phase==2);QCOMPARE(seal(root_),frozen);
        auto *entry=w.findChild<QPushButton*>("rebaseAbortRecoveryEntry");QVERIFY(entry&&entry->isEnabled()&&entry->isVisible());
        phase=0;drive(entry,phase,occupied?1:2,"independent draft backup",[&](QDialog*d,auto fail,auto click,auto step){
            if(phase==0&&d->objectName()=="rebaseAbortRiskDialog"){auto *risk=d->findChild<QListWidget*>("rebaseAbortRiskPaths");auto *untracked=d->findChild<QListWidget*>("rebaseAbortUntracked");auto *header=d->findChild<QLabel*>("rebaseAbortRiskHeader");auto *path=d->findChild<QLineEdit*>("rebaseAbortDraftVault");auto *consent=d->findChild<QCheckBox*>("rebaseAbortDraftConsent");auto *run=d->findChild<QPushButton*>("rebaseAbortDraftBackupRun");auto *cancel=d->findChild<QPushButton*>("rebaseAbortRiskCancel");
                if(!risk||!untracked||!header||!path||!consent||!run||!cancel||!cancel->isDefault()||risk->count()<1||untracked->count()!=1||untracked->item(0)->text()!="keep.txt"||!header->text().contains(original)||!header->text().contains("refs/heads/replay")||w.rebaseAbortReceipt_.draft_backup_challenge().size()!=32||w.rebaseAbortReceipt_.write_allowed()||consent->isChecked()||run->isEnabled()){fail("unverified backup scope");return;}
                bool focus=false;for(int j=0;j<risk->count();++j)focus|=risk->item(j)->text()=="focus.txt";if(!focus){fail("edited tracked conflict missing");return;}
                path->setText(vault);untracked->item(0)->setCheckState(Qt::Checked);if(run->isEnabled()){fail("backup enabled without consent");return;}consent->setChecked(true);if(!run->isEnabled()||!captureCommonFixture(d,"GD-208-actual-draft-backup-review")){fail("backup review/capture");return;}step(1);click(run);return;}
            if(!occupied&&phase==1&&d->objectName()=="rebaseAbortDraftBackupResult"){auto *box=qobject_cast<QMessageBox*>(d);if(!box||!box->text().contains(QStringLiteral("独立核验成功"))||!box->text().contains(vault)||!box->text().contains(QStringLiteral("未执行中止或修改源"))){fail("actual verified backup result missing");return;}step(2);click(box->button(QMessageBox::Close));return;}fail("unexpected draft backup modal");});
        QVERIFY(allOk);QCOMPARE(seal(root_),frozen);
        auto auditState=[&](int action,int state){int count=0;for(const auto &r:w.core_.taskAudit().records())if(r.action==action&&r.state==state)++count;return count;};
        using Request=gitdock::v1::Request;
        QCOMPARE(auditState(Request::kRebaseAbortDraftBackup,occupied?TaskAudit::Failed:TaskAudit::Completed),1);
        if(occupied){QCOMPARE(seal(vault),vaultBefore);QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());QCOMPARE(oid("REBASE_HEAD"),stopped);QCOMPARE(read("focus.txt"),draft);}
        else{const auto saved=seal(vault);QVERIFY(saved.size()>=2);bool archive=false,receipt=false;for(auto it=saved.cbegin();it!=saved.cend();++it){if(it.value().startsWith("GITDOCK-REBASE-DRAFT\x01")){archive=it.value().contains(draft)&&it.value().contains(kept)&&it.value().contains(frozen.value(".git/index"));}if(it.value().startsWith("GITDOCK-REBASE-DRAFT-RECEIPT\x01"))receipt=true;}QVERIFY(archive&&receipt);
            if(skip){
                // The application exposes no source multi-step skip writer. Only
                // this external disposable fixture actor performs the skip,
                // after independent backup bytes and no-collateral assertions.
                QVERIFY(!native({"rebase","--skip"}));QCOMPARE(oid("REBASE_HEAD"),original);QCOMPARE(oid("HEAD"),onto);QCOMPARE(read("focus.txt"),QByteArray("target focus\n"));QCOMPARE(read("automatic.txt"),QByteArray("base\n"));QCOMPARE(read("keep.txt"),kept);QCOMPARE(oid("refs/remotes/origin/replay"),original);const auto next=seal(root_);
                // Query the actual same source after the native external actor.
                // No write or refresh-based recovery is inferred from the old selection.
                phase=0;auto *actual=w.findChild<QPushButton*>("recoveryLiveButton");QVERIFY(actual&&actual->isEnabled());
                drive(actual,phase,2,"actual next stopped item",[&](QDialog*d,auto fail,auto click,auto step){if(phase==0&&progress(d,2,original)){step(1);click(d->findChild<QPushButton*>("recoveryLiveView"));return;}if(phase==1){auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows");if(rows&&rows->rowCount()==1&&rows->item(0,0)->text()=="last.txt"&&captureCommonFixture(d,"GD-203-actual-next-after-external-skip")){step(2);click(d->findChild<QPushButton*>("recoveryLiveClose"));return;}}fail("actual next replay not observed");});QVERIFY(allOk&&phase==2);QCOMPARE(seal(root_),next);
            }else{
                QVERIFY(native({"rebase","--abort"}));QCOMPARE(oid("HEAD"),original);QCOMPARE(read(".git/HEAD"),QByteArray("ref: refs/heads/replay\n"));QCOMPARE(read("focus.txt"),QByteArray("replay focus\n"));QCOMPARE(read("automatic.txt"),QByteArray("replay automatic\n"));QCOMPARE(read("last.txt"),QByteArray("replay last\n"));QCOMPARE(read("keep.txt"),kept);QCOMPARE(oid("refs/remotes/origin/replay"),original);const auto restored=seal(root_);
                phase=0;drive(entry,phase,2,"actual abort readback",[&](QDialog*d,auto fail,auto click,auto step){if(phase==0){auto *go=d->findChild<QPushButton*>("rebaseAbortReviewNow");if(go){step(1);click(go);return;}}if(phase==1&&d->objectName()=="rebaseAbortResultDialog"){auto *head=d->findChild<QLabel*>("rebaseAbortResultHead");auto *notice=d->findChild<QLabel*>("rebaseAbortResultNotice");auto *remaining=d->findChild<QListWidget*>("rebaseAbortRemainingPaths");if(head&&notice&&remaining&&head->text().contains(original)&&head->text().contains("refs/heads/replay")&&notice->text().contains(QStringLiteral("另存草稿记录已重新核验"))&&remaining->count()==1&&remaining->item(0)->text()=="keep.txt"&&captureCommonFixture(d,"GD-208-actual-external-abort-with-verified-backup")){step(2);click(d->findChild<QPushButton*>("rebaseAbortResultClose"));return;}}fail("actual backed-up abort receipt mismatch");});QVERIFY(allOk&&phase==2);QCOMPARE(seal(root_),restored);
            }QCOMPARE(seal(vault),saved);
        }
        const auto after=seal(root_);auto *audit=w.findChild<QPushButton*>("taskAuditButton");QVERIFY(audit&&audit->isEnabled());phase=0;
        drive(audit,phase,1,"actual audit record",[&](QDialog*d,auto fail,auto,auto step){auto *rows=d->findChild<QTableWidget*>("taskAuditTable");if(!rows){fail("no real audit table");return;}int row=-1;for(int j=0;j<rows->rowCount();++j)if(rows->item(j,1)&&rows->item(j,1)->text()==QStringLiteral("实际变基草稿持久备份")){if(row>=0){fail("duplicate backup action");return;}row=j;}if(row<0){fail("backup record absent");return;}rows->selectRow(row);if(!captureCommonFixture(d,"GD-231-actual-draft-backup-task")){fail("audit capture");return;}step(1);if(!postModal(d,"reject"))fail("audit close");});QVERIFY(allOk&&phase==1);QCOMPARE(seal(root_),after);
#endif
    }

    void ordinaryRebasePrivateActionActualDialog_data(){QTest::addColumn<QString>("format");QTest::addColumn<bool>("doContinue");for(auto f:{"sha1","sha256"})for(bool cont:{false,true})QTest::newRow(qPrintable(QString::fromLatin1(f)+(cont?"-continue":"-skip")))<<QString::fromLatin1(f)<<cont;}
    void ordinaryRebasePrivateActionActualDialog(){
        QFETCH(QString,format);QFETCH(bool,doContinue);QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.precomposeunicode","true"}));
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(git({"switch","-c","replay"}));QVERIFY(write("focus.txt","replay\nkeep\n"));QVERIFY(git({"commit","-qam","replay"}));
        QVERIFY(git({"switch","main"}));QVERIFY(write("focus.txt","target\nkeep\n"));QVERIFY(git({"commit","-qam","target"}));const auto onto=read(".git/refs/heads/main").trimmed();
        QVERIFY(git({"switch","replay"}));QVERIFY(!git({"rebase","--merge","main"}));
        // Independent native fixture actor prepares the staged result before opening the actual UI; app must not change it.
        if(doContinue){QVERIFY(write("focus.txt","resolved by fixture\nkeep\n"));QVERIFY(git({"add","focus.txt"}));}
        const auto original=read(".git/refs/heads/replay"),before=read(".git/index"),work=read("focus.txt"),head=read(".git/HEAD"),todo=read(".git/rebase-merge/done");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;int phase=0;bool scope=false,verified=false,captured=false,failed=false,timedOut=false;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(failed||timedOut){postModal(d,"reject");return;}
            if(phase==0){if(auto *view=d->findChild<QPushButton*>("recoveryLiveView")){if(view->isEnabled()){phase=1;QMetaObject::invokeMethod(view,"click",Qt::QueuedConnection);}}return;}
            if(phase==1){if(auto *action=d->findChild<QPushButton*>(doContinue?"ordinaryRebaseContinue":"ordinaryRebaseSkip")){if(!action->isEnabled()){failed=true;postModal(d,"reject");return;}phase=2;postModal(action,"click");}return;}
            if(phase==2){if(auto *confirm=d->findChild<QPushButton*>("ordinaryRebaseActionConfirm")){
                auto *rows=d->findChild<QTableWidget*>("ordinaryRebaseActionPaths");scope=rows&&rows->rowCount()==1&&rows->item(0,0)&&rows->item(0,0)->text()=="focus.txt"&&confirm->isEnabled();if(scope)captured=captureCommonFixture(d,doContinue?"GD-206-private-continue-review":"GD-207-private-skip-review");if(!scope||!captured){failed=true;postModal(d,"reject");return;}phase=3;QMetaObject::invokeMethod(confirm,"click",Qt::QueuedConnection);}return;}
            if(phase==3){if(auto *result=d->findChild<QLabel*>("ordinaryRebaseActionResult")){
                auto *close=d->findChild<QPushButton*>("ordinaryRebaseActionClose");const auto id=QRegularExpression(QStringLiteral("[0-9a-f]{%1}").arg(onto.size())).match(result->text()).captured();verified=id.size()==onto.size()&&(doContinue?id!=QString::fromUtf8(onto):id==QString::fromUtf8(onto));phase=4;if(close)QMetaObject::invokeMethod(close,"click",Qt::QueuedConnection);else QMetaObject::invokeMethod(d,"reject",Qt::QueuedConnection);}return;}
        });QTimer watchdog;watchdog.setSingleShot(true);connect(&watchdog,&QTimer::timeout,&window,[&]{timedOut=true;unwindFixtureModals();});watchdog.start(35000);timer.start();window.core_.start();QTRY_VERIFY_WITH_TIMEOUT((phase==4||failed||timedOut)&&!window.active_&&!QApplication::activeModalWidget(),40000);timer.stop();watchdog.stop();QVERIFY2(!failed&&!timedOut&&scope&&verified&&captured,qPrintable(fixtureModalState(window,phase)));QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/replay"),original);QCOMPARE(read(".git/rebase-merge/done"),todo);QVERIFY(QFileInfo(QDir(root_).filePath(".git/rebase-merge")).isDir());
    }

    void recoveryLabRealConflictsBackupCancelAndSkipReadback(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool firstOk=false,textOk=false,binaryOk=false,continueOk=false,backupOk=false,retainedOk=false,resultOk=false,outcomeOk=false;int stage=0;
        QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *box=qobject_cast<QMessageBox*>(d)){
                if(box->objectName()=="recoveryLabBackupConfirm"){
                    backupOk=box->text().contains(QStringLiteral("校验摘要"))&&box->defaultButton()==box->button(QMessageBox::Cancel);
                    if(stage==4){++stage;box->button(QMessageBox::Cancel)->click();return;}
                }
                if(auto *yes=box->button(QMessageBox::Yes)){yes->click();return;}box->reject();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("recoveryLabRows")){
                auto *cont=d->findChild<QPushButton*>("recoveryLabContinue"),*resolve=d->findChild<QPushButton*>("recoveryLabResolve");
                if(stage==0){firstOk=rows->rowCount()==2&&cont&&!cont->isEnabled();for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)->text()=="fixture.txt")rows->selectRow(i);++stage;resolve->click();return;}
                if(stage==1){textOk=rows->rowCount()==1&&rows->item(0,0)->text()=="fixture.bin";++stage;resolve->click();return;}
                if(stage==2){binaryOk=rows->rowCount()==0&&cont&&cont->isEnabled();++stage;cont->click();return;}
                if(stage==3){continueOk=rows->rowCount()==1&&rows->item(0,0)->text()=="second.txt"&&!cont->isEnabled();++stage;d->findChild<QPushButton*>("recoveryLabSkip")->click();return;}
                if(stage==5){retainedOk=window.recoveryLabSnapshot_.backup_count()==1;++stage;d->findChild<QPushButton*>("recoveryLabSkip")->click();return;}
                if(stage==6){resultOk=rows->rowCount()==0&&window.recoveryLabSnapshot_.completed()&&window.recoveryLabSnapshot_.backup_count()==1;++stage;d->findChild<QPushButton*>("recoveryLabOutcome")->click();return;}
            }
            if(auto *choice=d->findChild<QComboBox*>("recoveryLabChoice")){
                if(auto *manual=d->findChild<QTextEdit*>("recoveryLabManual")){
                    choice->setCurrentIndex(choice->count()-1);manual->setPlainText("manual fixture\n");
                }else choice->setCurrentIndex(choice->count()-1);
                d->findChild<QPushButton*>("recoveryLabStage")->click();return;
            }
            if(auto *diff=d->findChild<QTextEdit*>("recoveryLabRangeDiff")){outcomeOk=diff->toPlainText().contains("fixture");++stage;d->reject();return;}
            d->reject();
        });
        timer.start();window.recoveryLab_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==5&&!window.active_,30000);
        QVERIFY(firstOk&&textOk&&binaryOk&&continueOk&&backupOk);
        window.recoveryLab_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==8&&!window.active_,30000);QVERIFY(resultOk&&outcomeOk&&retainedOk&&backupOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }

#if defined(Q_OS_LINUX)
    void migrationSelectedSvnAndPerforceCoreReadiness(){
        QTemporaryDir external;QVERIFY(external.isValid());
        const auto parent=QFileInfo(external.path()).canonicalFilePath();QVERIFY(!parent.isEmpty());
        const auto source=QDir(parent).filePath("local svn fixture"),target=QDir(parent).filePath("selected target");
        QVERIFY(QDir().mkpath(source));QVERIFY(QDir().mkpath(target));
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const auto index=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        int phase=0;bool svn=false,p4=false;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=guard.next(w,phase);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(w,phase,why);};
            if(auto *run=d->findChild<QPushButton*>("migrationBridgeRun")){
                auto *kind=d->findChild<QComboBox*>("migrationBridgeKind");auto *src=d->findChild<QLineEdit*>("migrationBridgeSource");auto *dst=d->findChild<QLineEdit*>("migrationBridgeTarget");
                if((phase!=0&&phase!=2)||!kind||!src||!dst){fail("selected migration form missing");return;}
                kind->setCurrentIndex(phase==0?0:1);src->setText(phase==0?source:QStringLiteral("//depot/private-fixture/..."));dst->setText(target);
                ++phase;guard.post(w,phase,run,"click");return;
            }
            auto *status=d->findChild<QLabel*>("migrationTargetReviewStatus");auto *map=d->findChild<QLabel*>("migrationTargetReviewMapping");
            if(!status||!map||d->windowTitle()!=QStringLiteral("所选迁移目录 · 只读核验")){fail("actual core selected migration result missing");return;}
            QString all;for(auto *l:d->findChildren<QLabel*>())all+=l->text();
            if(phase==1){
                svn=status->text().contains(source)&&status->text().contains(target)&&status->text().contains(QStringLiteral("目录可枚举且为空"))&&map->text().contains("trunk");
                if(!svn||!guard.capture(w,phase,d,"GD-151")){fail("actual selected SVN empty observation mismatch");return;}
            }else if(phase==3){
                p4=status->text().contains(target)&&status->text().contains(QStringLiteral("实际目录非空"))&&status->text().contains(QStringLiteral("未连接外部来源"))&&map->text().contains(QStringLiteral("当前快照"))&&!all.contains("private-fixture")&&!all.contains("//depot");
                if(!p4||!guard.capture(w,phase,d,"GD-152")){fail("actual selected P4 occupied/no-connect observation mismatch");return;}
            }else{fail("unexpected selected migration phase");return;}
            if(!all.contains(QStringLiteral("没有导入、克隆、同步或可执行计划"))){fail("read-only boundary missing");return;}
            ++phase;guard.post(w,phase,d,"reject");
        });
        guard.begin();timer.start();guard.post(w,phase,w.migrationBridge_,"click");
        QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(svn);
        QFile sentinel(QDir(target).filePath(".foreign"));QVERIFY(sentinel.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(sentinel.write("foreign"),qint64(7));sentinel.close();
        guard.begin();timer.start();guard.post(w,phase,w.migrationBridge_,"click");
        QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==4&&!w.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(p4);
        QVERIFY(sentinel.open(QIODevice::ReadOnly));QCOMPARE(sentinel.readAll(),QByteArray("foreign"));QCOMPARE(QDir(target).entryList(QDir::AllEntries|QDir::Hidden|QDir::System|QDir::NoDotAndDotDot),QStringList{".foreign"});
        QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/refs/heads/main"),ref);
    }
#endif
    void migrationBridgeAndQuiltActualLocalPreflight(){
        QTemporaryDir external;QVERIFY(external.isValid());
        const auto make=[&](const QString &name,const QByteArray &bytes){QFile f(external.filePath(name));return f.open(QIODevice::WriteOnly)&&f.write(bytes)==bytes.size()&&f.flush();};
        QVERIFY(QDir(external.path()).mkdir("target"));
        QVERIFY(make("authors","fixture=Fixture <fixture@example.invalid>\nfixture=Other <other@example.invalid>\nbad\n"));
        QVERIFY(make("series","first.patch -p1\nsecond.patch\n"));
        QVERIFY(make("first.patch","Subject: first\nFrom: Fixture <fixture@example.invalid>\n\ndiff --git a/focus.txt b/focus.txt\n--- a/focus.txt\n+++ b/focus.txt\n@@ -1,2 +1,2 @@\n-head\n+first\n keep\n"));
        QVERIFY(make("second.patch","Subject: second\n\ndiff --git a/focus.txt b/focus.txt\n--- a/focus.txt\n+++ b/focus.txt\n@@ -1,2 +1,2 @@\n-first\n+second\n keep\n"));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        bool bridgeOk=false,quiltOk=false;int stage=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(window,stage,why);};
            if(auto *run=d->findChild<QPushButton*>("migrationBridgeRun")){
                auto *kind=d->findChild<QComboBox*>("migrationBridgeKind");auto *source=d->findChild<QLineEdit*>("migrationBridgeSource");auto *target=d->findChild<QLineEdit*>("migrationBridgeTarget");auto *authors=d->findChild<QLineEdit*>("migrationBridgeAuthors");
                if(stage!=0||!kind||kind->count()<4||!source||!target||!authors){fail("actual CVS bridge selector absent");return;}kind->setCurrentIndex(3);source->setText("fixture-module");target->setText(external.filePath("target"));authors->setText(external.filePath("authors"));guard.post(window,stage,run,"click");return;
            }
            if(auto *run=d->findChild<QPushButton*>("migrationQuiltRun")){
                auto *dir=d->findChild<QLineEdit*>("migrationQuiltDir");if(stage!=1||!dir){fail("actual Quilt selected directory absent");return;}dir->setText(external.path());guard.post(window,stage,run,"click");return;
            }
            QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
            if(auto *status=d->findChild<QLabel*>("migrationBridgeStatus")){
                auto *map=d->findChild<QLabel*>("migrationBridgeMapping");
                bridgeOk=stage==0&&d->windowTitle()==QStringLiteral("迁移桥接预检结果")&&labels.contains("GD-155")&&status->text().contains(QStringLiteral("观察时为空"))&&status->text().contains(QFileInfo(external.filePath("target")).canonicalFilePath())&&map&&map->text().contains("cvsps")&&map->text().contains("1, 2")&&map->text().contains(QStringLiteral("格式异常行：3"))&&!labels.contains("example.invalid")&&labels.contains(QStringLiteral("没有导入或可执行计划"));
                if(!bridgeOk){fail("actual redacted CVS bridge result mismatch");return;}if(!guard.capture(window,stage,d,"GD-155"))return;++stage;
            }else if(auto *status=d->findChild<QLabel*>("migrationQuiltStatus")){
                auto *rows=d->findChild<QTableWidget*>("migrationQuiltRows");
                const auto alg=window.repo_.object_format()=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1;
                const QByteArray expected="second\nkeep\n";const auto blob=QCryptographicHash::hash(QByteArray("blob ")+QByteArray::number(expected.size())+'\0'+expected,alg);
                const auto treeData=QByteArray("100644 focus.txt")+'\0'+blob;const auto tree=QString::fromLatin1(QCryptographicHash::hash(QByteArray("tree ")+QByteArray::number(treeData.size())+'\0'+treeData,alg).toHex());
                quiltOk=stage==1&&d->windowTitle()==QStringLiteral("Quilt 补丁队列预检结果")&&status->text().contains(QStringLiteral("逐项预检完成"))&&rows&&rows->rowCount()==2&&rows->columnCount()==4&&rows->item(0,0)&&rows->item(1,0)&&rows->item(0,1)&&rows->item(1,1)&&rows->item(0,3)&&rows->item(1,3)&&rows->item(0,0)->text()=="1"&&rows->item(1,0)->text()=="2"&&rows->item(0,1)->text().startsWith("first.patch / ")&&rows->item(1,1)->text().startsWith("second.patch / ")&&rows->item(0,3)->text().contains(QStringLiteral("通过"))&&rows->item(1,3)->text().contains(QStringLiteral("通过"))&&labels.contains(tree);
                if(!quiltOk){fail("actual ordered Quilt independent tree readback mismatch");return;}if(!guard.capture(window,stage,d,"GD-153"))return;++stage;
            }else{fail("unexpected migration bridge/Quilt modal");return;}guard.post(window,stage,d,"reject");
        });
        guard.begin();timer.start();guard.post(window,stage,window.migrationBridge_,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(bridgeOk);
        guard.begin();timer.start();guard.post(window,stage,window.migrationQuilt_,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),35000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(quiltOk&&guard.captures==QSet<QString>({"GD-153","GD-155"}));
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
        QVERIFY(QDir(external.filePath("target")).entryList(QDir::NoDotAndDotDot|QDir::AllEntries).isEmpty());
    }

    void migrationCvsToolsAndWebObservedWithoutLaunching(){
        QTemporaryDir external;QVERIFY(external.isValid());QVERIFY(QDir(external.path()).mkdir("CVS"));
        QFile entries(external.filePath("CVS/Entries"));QVERIFY(entries.open(QIODevice::WriteOnly));QVERIFY(entries.write("/focus.txt/1.1/fixture//\n")>0);entries.close();
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        bool cvsOk=false,toolOk=false,webOk=false;int stage=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(window,stage,why);};
            if(auto *run=d->findChild<QPushButton*>("migrationCvsRun")){auto *dir=d->findChild<QLineEdit*>("migrationCvsDirectory");if(stage!=0||!dir){fail("actual CVS target selector absent");return;}dir->setText(external.path());guard.post(window,stage,run,"click");return;}
            if(auto *input=qobject_cast<QInputDialog*>(d)){auto *combo=input->findChild<QComboBox*>();if(stage!=1||!combo||combo->count()<=3){fail("actual gitk selector absent");return;}combo->setCurrentIndex(3);guard.post(window,stage,input,"accept");return;}
            if(auto *run=d->findChild<QPushButton*>("migrationWebRun")){if(stage!=2){fail("unexpected web input phase");return;}guard.post(window,stage,run,"click");return;}
            QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
            if(auto *status=d->findChild<QLabel*>("migrationCvsStatus")){
                auto *rows=d->findChild<QTableWidget*>("migrationCvsRows");
                cvsOk=stage==0&&d->windowTitle()==QStringLiteral("CVS 单提交导出目标复核")&&status->text().contains(QStringLiteral("检测到 CVS/Entries"))&&status->text().contains(QString::fromStdString(window.repo_.head_oid()))&&status->text().contains(QFileInfo(external.path()).canonicalFilePath())&&rows&&rows->rowCount()==1&&rows->columnCount()==3&&rows->item(0,0)&&rows->item(0,0)->text()=="focus.txt"&&labels.contains(QStringLiteral("不会写 CVS 工作副本或远端"));
                if(!cvsOk){fail("actual CVS source/target marker scope mismatch");return;}if(!guard.capture(window,stage,d,"GD-156"))return;++stage;
            }else if(auto *status=d->findChild<QLabel*>("migrationToolStatus")){
                auto *fallback=d->findChild<QPushButton*>("migrationToolFallback");toolOk=stage==1&&status->text().contains(QStringLiteral("命令：gitk"))&&status->text().contains("git version")&&fallback&&fallback->isEnabled()&&labels.contains(QStringLiteral("不验证依赖完整性、启动成功"));
                if(!toolOk){fail("actual gitk capability-only observation mismatch");return;}if(!guard.capture(window,stage,d,"GD-160"))return;++stage;
            }else if(auto *status=d->findChild<QLabel*>("migrationWebStatus")){
                webOk=stage==2&&status->text().contains("127.0.0.1:1234")&&labels.contains(QStringLiteral("没有启动任何网页服务"));if(!webOk){fail("actual loopback port observation mismatch");return;}++stage;
            }else{fail("unexpected migration target/tool/web modal");return;}guard.post(window,stage,d,"reject");
        });
        auto start=[&](QPushButton *button){guard.begin();timer.start();guard.post(window,stage,button,"click");};
        start(window.migrationCvs_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(cvsOk);
        start(window.migrationTool_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(toolOk&&guard.captures==QSet<QString>({"GD-156","GD-160"}));
        start(window.migrationWeb_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==3&&!window.active_),35000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(webOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
        QVERIFY(entries.open(QIODevice::ReadOnly));QCOMPARE(entries.readAll(),QByteArray("/focus.txt/1.1/fixture//\n"));
    }

    void migrationSelectedDiagnosticRoutesActualLocal_data(){
        QTest::addColumn<int>("tool");QTest::addColumn<bool>("selectedFile");QTest::addColumn<bool>("cancel");
        QTest::newRow("GD157-local-module-mapping")<<0<<false<<false;
        QTest::newRow("GD158-fresh-rebase")<<1<<false<<false;
        QTest::newRow("GD158-no-range-close")<<1<<false<<true;
        QTest::newRow("GD160-same-range")<<3<<false<<false;
        QTest::newRow("GD160-file-history")<<3<<true<<false;
        QTest::newRow("GD160-cancel-preserves-page")<<3<<false<<true;
        QTest::newRow("GD163-to-162")<<5<<false<<false;
    }
    void migrationSelectedDiagnosticRoutesActualLocal(){
        QFETCH(int,tool);QFETCH(bool,selectedFile);QFETCH(bool,cancel);
        QVERIFY(git({"branch","migration-base"}));QVERIFY(git({"commit","-qm","migration source commit"}));
        QVERIFY(git({"config","gitcvs.enabled","true"}));QVERIFY(git({"config","gitcvs.ext.enabled","false"}));
        const auto config=read(".git/config"),index=read(".git/index"),work=read("focus.txt"),head=read(".git/HEAD"),
            tip=read(".git/refs/heads/main"),base=read(".git/refs/heads/migration-base");
        const auto tipOid=QString::fromUtf8(tip).trimmed(),baseOid=QString::fromUtf8(base).trimmed();
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.historyNav_->click();QVERIFY(w.scope_->findData(baseOid)>=0);
        if(tool==3){
            w.scope_->setCurrentIndex(w.scope_->findData(selectedFile?tipOid:baseOid));
            QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.model_.rowCount()>0,30000);
            w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty()&&w.files_->rowCount()>0,30000);
            w.files_->selectRow(0);
            if(cancel){w.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!w.active_,30000);}
        }
        const auto scope=w.scope_->currentData().toString(),detail=w.detailOid_,originalBase=w.baseOid_;auto *origin=w.pages_->currentWidget();
        const auto tree=w.repo_.tree_id();
        int stage=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,stage);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(w,stage,why);};
            if(stage==0){
                auto *input=qobject_cast<QInputDialog*>(d);auto *combo=input?input->findChild<QComboBox*>():nullptr;
                if(!combo||combo->count()<=tool){fail("actual migration tool selection absent");return;}
                combo->setCurrentIndex(tool);++stage;guard.post(w,stage,input,"accept");return;
            }
            if(stage==1){
                auto *status=d->findChild<QLabel*>("migrationToolStatus");auto *context=d->findChild<QLabel*>("migrationToolContext");auto *go=d->findChild<QPushButton*>("migrationToolFallback");
                const auto exactRoot=QString::fromStdString(w.repo_.root());
                auto normalize=[](QString value){
                    value=QDir::fromNativeSeparators(value);
#if defined(Q_OS_WIN)
                    if(value.startsWith("//?/UNC/",Qt::CaseInsensitive))value="//"+value.mid(8);
                    else if(value.startsWith("//?/"))value=value.mid(4);
#endif
                    return QDir::cleanPath(value);
                };
                const auto shown=normalize(exactRoot);
                // Independently verify the observed core root is the exact
                // disposable fixture directory; do not accept a mere path
                // substring or replace the typed authorization identity.
                const auto canonicalFixture=QFileInfo(root_).canonicalFilePath();
                const auto canonicalObserved=QFileInfo(shown).canonicalFilePath();
                const bool fixtureBound=!canonicalFixture.isEmpty()&&!canonicalObserved.isEmpty()&&normalize(canonicalFixture)==normalize(canonicalObserved);
                const bool controls=status&&context&&go;
                const bool visible=controls&&context->text().startsWith(QStringLiteral("项目：")+shown+"\n")&&context->text().contains(QStringLiteral("打开时 HEAD：")+tipOid+"\n");
                const bool raw=controls&&context->accessibleDescription()==exactRoot&&context->toolTip().contains(exactRoot.toHtmlEscaped());
                if(!controls||!fixtureBound||!visible||!raw){fail(QStringLiteral("actual project's capability context lost: controls=%1 canonicalFixture=%2 visibleRootAndHead=%3 exactRawIdentity=%4").arg(controls).arg(fixtureBound).arg(visible).arg(raw));return;}
                if(tool==0){
                    auto *cvs=d->findChild<QLabel*>("migrationCvsServerConfig");
                    if(!cvs||!cvs->text().contains(QStringLiteral("直接配置启用"))||!cvs->text().contains(QStringLiteral("直接配置禁用"))){fail("actual CVS direct config observation mismatch");return;}
                }
                if(tool==1){
                    auto *from=d->findChild<QComboBox*>("migrationRewriteSource");auto *onto=d->findChild<QComboBox*>("migrationRewriteTarget");
                    if(!from||!onto||go->isEnabled()){fail("unsafe implicit rebase conversion");return;}
                    if(cancel){stage=4;guard.click(w,stage,d,QStringLiteral("关闭"));return;}
                    from->setCurrentIndex(from->findData(tipOid));onto->setCurrentIndex(onto->findData(tipOid));
                    if(go->isEnabled()){fail("same-tip rewrite unexpectedly enabled");return;}
                    onto->setCurrentIndex(onto->findData(baseOid));if(!go->isEnabled()){fail("known different branch range unavailable");return;}
                    auto *range=d->findChild<QLabel*>("migrationRewriteRange");if(!range||!range->text().contains(tipOid)||!range->text().contains(baseOid)){fail("actual selected rewrite range identity mismatch");return;}
                    if(!guard.capture(w,stage,d,"GD-158"))return;
                }
                if(tool==3){
                    if(cancel){stage=4;guard.click(w,stage,d,QStringLiteral("关闭"));return;}
                    if(selectedFile){auto *file=d->findChild<QCheckBox*>("migrationHistorySelectedFile");if(!file){fail("exact selected file route absent");return;}file->setChecked(true);}
                    else{stage=4;guard.post(w,stage,go,"click");return;}
                }
                if(tool==5){QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();if(!labels.contains(QStringLiteral("未配置可用入口"))){fail("missing explicit unknown web address");return;}if(!guard.capture(w,stage,d,"GD-163"))return;}
                ++stage;guard.post(w,stage,go,"click");return;
            }
            if(stage==2&&tool==0){
                auto *rows=d->findChild<QTableWidget*>("migrationCvsServerModules");bool main=false,branch=false;
                if(rows)for(int r=0;r<rows->rowCount();++r)if(rows->item(r,0)&&rows->item(r,1)&&rows->item(r,2)){
                    main|=rows->item(r,0)->text()=="main"&&rows->item(r,1)->text()=="refs/heads/main"&&rows->item(r,2)->text()==tipOid;
                    branch|=rows->item(r,0)->text()=="migration-base"&&rows->item(r,1)->text()=="refs/heads/migration-base"&&rows->item(r,2)->text()==baseOid;
                }
                if(!main||!branch){fail("actual CVS module mapping ref snapshot mismatch");return;}if(!guard.capture(w,stage,d,"GD-157"))return;stage=3;guard.click(w,stage,d,QStringLiteral("关闭映射"));return;
            }
            if(stage==3&&tool==0){stage=4;guard.click(w,stage,d,QStringLiteral("关闭"));return;}
            if(stage==2&&tool==1){
                auto *steps=d->findChild<QListWidget*>("rebaseSteps");auto *execute=d->findChild<QPushButton*>("rebaseExecuteBlocked");
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(!steps||steps->count()!=1||!steps->item(0)->text().contains("migration source commit")||!labels.contains(tipOid)||!labels.contains(baseOid)||!execute||execute->isEnabled()){
                    fail("real selected native rebase plan mismatch");return;}
                stage=4;guard.post(w,stage,d,"reject");return;
            }
            if(stage==2&&tool==3&&selectedFile){
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(d->windowTitle()!=QStringLiteral("固定提交文件历史")||!labels.contains("focus.txt")||!labels.contains(detail)){fail("actual fixed file history destination mismatch");return;}
                stage=4;guard.post(w,stage,d,"reject");return;
            }
            if(stage==2&&tool==5){
                auto *project=d->findChild<QLabel*>("migrationWebProject");auto *run=d->findChild<QPushButton*>("migrationWebRun");auto *port=d->findChild<QSpinBox*>("migrationWebPort");
                if(!project||!project->text().contains(root_)||!project->text().contains(tipOid)||!run||!port){fail("GD162 project context lost");return;}
                port->setValue(1234);++stage;guard.post(w,stage,run,"click");return;
            }
            if(stage==3&&tool==5){
                auto *project=d->findChild<QLabel*>("migrationWebProject");auto *status=d->findChild<QLabel*>("migrationWebStatus");
                if(!project||!project->text().contains(root_)||!project->text().contains(tipOid)||!status||!status->text().contains("127.0.0.1:1234")){fail("actual same-project loopback result mismatch");return;}
                QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                if(!labels.contains(QStringLiteral("没有启动任何网页服务"))){fail("actual loopback result no-service disclaimer absent");return;}
                // The small modal may size to its text only. Use a normal
                // inspection viewport in capture mode, never a synthetic image.
                if(!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE")){d->resize(std::max(d->width(),720),std::max(d->height(),420));if(d->layout())d->layout()->activate();}
                if(!guard.capture(w,stage,d,"GD-162"))return;
                stage=4;guard.click(w,stage,d,QStringLiteral("关闭"));return;
            }
            fail("unexpected migration route modal");
        });
        guard.begin();timer.start();guard.post(w,stage,w.migrationTool_,"click");
        QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!w.active_&&!QApplication::activeModalWidget()),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(stage,4);
        QCOMPARE(w.repo_.tree_id(),tree);QCOMPARE(w.scope_->currentData().toString(),scope);
        if(cancel){QCOMPARE(w.pages_->currentWidget(),origin);QCOMPARE(w.detailOid_,detail);QCOMPARE(w.baseOid_,originalBase);}
        if(tool==3&&!cancel)QCOMPARE(w.pages_->currentWidget(),w.historyPage_);
        QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/HEAD"),head);
        QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/migration-base"),base);
    }

    void storageStreamLocalExportAndRestrictedImportPreview(){
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main");
        const auto output=temp_.filePath(QString("stream output %1").arg(fixture_));QVERIFY(QDir().mkdir(output));
        auto input=QDir(output).filePath("gitdock-stream-fixture.stream");
        auto readStream=[&]{QFile f(input);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        bool exported=false,imported=false;int stage=0;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        auto sha=[](const QByteArray &bytes){return QString::fromLatin1(QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex());};
        const auto source=window.detailOid_.isEmpty()?QString::fromStdString(window.repo_.head_oid()):window.detailOid_;
        QByteArray streamBytes;
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;auto fail=[&](const QString &why){guard.fail(window,stage,why);};
            if(auto *run=d->findChild<QPushButton*>("storageStreamGenerate")){
                auto *oid=d->findChild<QLineEdit*>("storageStreamOid");if(stage!=0||!oid||oid->text()!=source){fail("actual fixed stream source mismatch");return;}guard.post(window,stage,run,"click");return;
            }
            if(auto *path=d->findChild<QLineEdit*>("storageStreamInputPath")){
                auto *ok=d->findChild<QPushButton*>("storageStreamImportConfirm");if(stage<1||!ok){fail("actual selected stream input absent");return;}path->setText(input);guard.post(window,stage,ok,"click");return;
            }
            QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
            if(auto *dir=d->findChild<QLineEdit*>("storageStreamDirectory")){
                auto *id=d->findChild<QLineEdit*>("storageStreamId");auto *save=d->findChild<QPushButton*>("storageStreamWrite");auto *status=d->findChild<QLabel*>("storageStreamStatus");
                if(stage!=0||d->windowTitle()!=QStringLiteral("导出历史流（本地）")||!id||!save||!status||!labels.contains(source)||!labels.contains("refs/heads/gitdock-export")){fail("actual stream result source/private ref mismatch");return;}
                dir->setText(QFileInfo(output).canonicalFilePath());id->setText("fixture");
#ifdef Q_OS_LINUX
                auto *consent=d->findChild<QCheckBox*>("storageStreamPublishConsent");if(!consent||consent->isChecked()||save->isEnabled()){fail("protected stream consent gate absent");return;}
                consent->setChecked(true);if(!save->isEnabled()){fail("explicit consent did not enable protected stream");return;}
                guard.post(window,stage,save,"click");return;
#else
                if(!save->isEnabled()){fail("valid stream local output disabled");return;}save->click();streamBytes=readStream();
                exported=streamBytes.startsWith("feature done\n")&&status->text().contains(QStringLiteral("读回校验"))&&status->text().contains(sha(streamBytes));
                if(!exported){fail("actual local stream readback digest mismatch");return;}if(!guard.capture(window,stage,d,"GD-140"))return;
                save->click();exported&=status->text().contains(QStringLiteral("同名"))&&readStream()==streamBytes;if(!exported){fail("actual stream no-overwrite refusal mismatch");return;}++stage;
#endif
            }else if(auto *status=d->findChild<QLabel*>("storageStreamPublishResult")){
                streamBytes=readStream();exported=stage==0&&streamBytes.startsWith("feature done\n")&&status->text().contains(QStringLiteral("读回校验"))&&status->text().contains(sha(streamBytes));
                if(!exported){fail("actual protected stream publication receipt mismatch");return;}if(!guard.capture(window,stage,d,"GD-140"))return;++stage;
            }else if(auto *status=d->findChild<QLabel*>("storageStreamImportStatus")){
                imported=stage==1&&d->windowTitle()==QStringLiteral("导入历史流（仅独立目标预检）")&&status->text().contains(QStringLiteral("读回校验通过"))&&status->text().contains(QStringLiteral("没有导入"))&&labels.contains(sha(streamBytes))&&labels.contains(source)&&labels.contains("refs/heads/gitdock-export");
                if(!imported){fail("actual private stream import readback mismatch");return;}if(!guard.capture(window,stage,d,"GD-141"))return;++stage;
            }else{fail("unexpected stream local output/import modal");return;}guard.post(window,stage,d,"reject");
        });
        auto start=[&](QPushButton *button){guard.begin();timer.start();guard.post(window,stage,button,"click");};
        start(window.storageStream_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(exported);
#ifdef Q_OS_LINUX
        bool collision=false;auto response=connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(r.has_failure()&&r.failure().code()==gitdock::v1::INVALID_REQUEST&&QString::fromStdString(r.failure().message()).contains(QStringLiteral("同名")))collision=true;});
        stage=0;const auto originalBytes=streamBytes;start(window.storageStream_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(collision&&!window.active_),35000);timer.stop();disconnect(response);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(collision);QCOMPARE(readStream(),originalBytes);stage=1;
#endif
        start(window.storageStreamImport_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==2&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(imported&&guard.captures==QSet<QString>({"GD-140","GD-141"}));
        const auto bytes=readStream();input=QDir(output).filePath("malicious.stream");QFile malicious(input);QVERIFY(malicious.open(QIODevice::WriteOnly));
        const QByteArray injected="feature done\nfeature export-marks=/fixture-forbidden\n"+bytes.mid(13);
        QCOMPARE(malicious.write(injected),qint64(injected.size()));malicious.close();
        // Explicitly observe a request bound to the new input, then await its
        // refusal. A queued entry by itself is not a completed test.
        const auto oldRequest=window.id_;start(window.storageStreamImport_);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(window.id_>oldRequest&&!window.active_&&!QApplication::activeModalWidget()),35000);QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QCOMPARE(stage,2);
        timer.stop();
#ifdef Q_OS_LINUX
        // Same actual previously exported file, explicitly chosen real empty
        // directory; then a controlled target change invalidates the old plan.
        QTemporaryDir destination;QVERIFY(destination.isValid());const auto dirPath=QFileInfo(destination.path()).canonicalFilePath();const auto selectedInput=QFileInfo(QDir(output).filePath("gitdock-stream-fixture.stream")).canonicalFilePath();QVERIFY(!selectedInput.isEmpty());auto fileBytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        const auto marker=QDir(dirPath).filePath("keep-existing");int selectedPhase=0;bool stale=false;MaintenanceCaptureDriver selectedGuard;QTimer selectedTimer;selectedTimer.setInterval(10);
        connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){if(selectedPhase==2&&r.has_failure()&&r.failure().code()==gitdock::v1::STALE_CONTEXT)stale=true;});
        connect(&selectedTimer,&QTimer::timeout,&window,[&]{auto *dlg=selectedGuard.next(window,selectedPhase);if(!dlg)return;auto fail=[&](const QString &why){selectedGuard.fail(window,selectedPhase,why);};
            if(auto *path=dlg->findChild<QLineEdit*>("storageStreamInputPath")){auto *target=dlg->findChild<QLineEdit*>("storageStreamSelectedTarget");auto *consent=dlg->findChild<QCheckBox*>("storageStreamTargetConsent");auto *go=dlg->findChild<QPushButton*>("storageStreamTargetReview");
                if(!target||!consent||consent->isChecked()||!go||go->isEnabled()){fail("actual selected target/consent fields absent");return;}path->setText(selectedInput);target->setText(dirPath);consent->setChecked(true);if(!go->isEnabled()){fail("exact consent did not enable selected review");return;}selectedGuard.post(window,selectedPhase,go,"click");return;}
            auto *status=dlg->findChild<QLabel*>("storageSelectedTargetStatus");auto *again=dlg->findChild<QPushButton*>("storageSelectedTargetRecheck");QString labels;for(auto *l:dlg->findChildren<QLabel*>())labels+=l->text();
            if(selectedPhase==0){if(!status||!again||!again->isEnabled()||!status->text().contains(QStringLiteral("实际读回通过"))||!status->text().contains(sha(streamBytes))||!labels.contains(source)||!labels.contains(dirPath)||!labels.contains(selectedInput)||!QDir(dirPath).entryList(QDir::Files|QDir::Hidden).isEmpty()){fail("actual selected empty target/stream receipt mismatch");return;}
                if(!selectedGuard.capture(window,selectedPhase,dlg,"GD-141-selected-empty-target"))return;QFile existing(marker);if(!existing.open(QIODevice::WriteOnly|QIODevice::NewOnly)||existing.write("retained")!=8){fail("external fixture target change failed");return;}existing.close();selectedPhase=2;selectedGuard.post(window,selectedPhase,again,"click");return;}
            if(selectedPhase==3){if(!status||!again||again->isEnabled()||!status->text().contains(QStringLiteral("实际目录非空"))||fileBytes(marker)!="retained"){fail("actual nonempty target was not blocked");return;}selectedPhase=4;selectedGuard.post(window,selectedPhase,dlg,"reject");return;}
            fail("unexpected actual selected target state");
        });
        selectedGuard.begin();selectedTimer.start();selectedGuard.post(window,selectedPhase,window.storageStreamImport_,"click");QTRY_VERIFY_WITH_TIMEOUT(!selectedGuard.problem.isEmpty()||(selectedPhase==2&&stale&&!window.active_),35000);selectedTimer.stop();QVERIFY2(selectedGuard.problem.isEmpty(),qPrintable(selectedGuard.problem));QVERIFY(stale);
        selectedPhase=3;selectedGuard.begin();selectedTimer.start();selectedGuard.post(window,selectedPhase,window.storageStreamImport_,"click");QTRY_VERIFY_WITH_TIMEOUT(!selectedGuard.problem.isEmpty()||(selectedPhase==4&&!window.active_),35000);selectedTimer.stop();QVERIFY2(selectedGuard.problem.isEmpty(),qPrintable(selectedGuard.problem));QCOMPARE(fileBytes(marker),QByteArray("retained"));
#endif
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void replacementInventoryNeverAppliesTypeConflict(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        QVERIFY(git({"update-ref","refs/replace/"+head,"HEAD^{tree}"}));const auto index=read(".git/index");
        bool shown=false,selected=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>("replacementRows");
            if(table&&table->rowCount()==1&&table->item(0,0)->text()==head&&table->item(0,1)->text()=="commit"&&table->item(0,3)->text()=="tree"&&
               table->item(0,4)->text()==QStringLiteral("类型不匹配")){shown=true;table->selectRow(0);auto *label=dialog->findChild<QLabel*>("replacementSelectedStatus");auto *original=dialog->findChild<QLabel*>("replacementSelectedOriginal");auto *write=dialog->findChild<QPushButton*>("replacementWriteBlocked");selected=label&&original&&write&&label->text().contains(QStringLiteral("类型不匹配"))&&original->text().contains(head)&&!write->isEnabled();if(selected)captured=captureCommonFixture(dialog,"GD-046");}
            dialog->accept();
        });
        timer.start();window.replacements_->click();QTRY_VERIFY_WITH_TIMEOUT(shown&&!window.active_,30000);QVERIFY(selected&&captured);
        QCOMPARE(read(".git/index"),index);
    }



    void advancedLogRealNativeSessionsAndPathBoundary_data(){QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);}
    void advancedLogRealNativeSessionsAndPathBoundary(){
        QFETCH(QString,format);QVERIFY(QDir(root_).mkdir("docs"));
        // FLOW-12: same disposable ordinary repository, actual native log
        // outputs, retained independent query records, no interactive shell.
        const QStringList subjects{"advanced path fixture one","advanced path fixture two","advanced path fixture three","token=FLOW12_PRIVATE_CANARY"};
        for(int i=0;i<subjects.size();++i){
            QVERIFY(write("docs/export plan.md",QString("fixture %1\n").arg(i).toUtf8(),i==0));
            QVERIFY(git({"add","--","docs/export plan.md"}));QVERIFY(git({"commit","--only","-qm",subjects[i],"--","docs/export plan.md"}));
        }
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        auto snapshot=[&]{QMap<QString,QByteArray> files;QDirIterator it(root_,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto path=it.next();QFile f(path);if(!f.open(QIODevice::ReadOnly))return QMap<QString,QByteArray>{};files.insert(path,f.readAll());}return files;};
        const auto before=snapshot();QVERIFY(!before.isEmpty());const auto scope=window.core_.taskAudit().currentTree();const auto tree=window.repo_.tree_id();
        auto *entry=window.findChild<QPushButton*>("advancedLogButton");auto *terminal=window.findChild<QPushButton*>("terminalOutputButton");auto *command=window.findChild<QPushButton*>("commandCenter");QVERIFY(entry&&terminal&&command);
        QPushButton *recent=nullptr;for(auto *button:window.findChildren<QPushButton*>())if(button->text()==QStringLiteral("▱  最近仓库"))recent=button;QVERIFY(recent);
        const QString validArgs="log\n--oneline\n--max-count=3\n--\ndocs/export plan.md",emptyArgs="log\n--oneline\n--max-count=3\n--\nmissing path",invalidArgs="log\n--oneline\n--max-count=3\n--pretty=format:%B\n--\ndocs/export plan.md";
        const auto firstRequest=window.id_;int stage=0;bool valid=true,auditCopied=false,lateSuppressed=false,unknownRefused=false;QString firstOutput,secondOutput;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,stage);if(!d)return;
            auto fail=[&](const QString &why){valid=false;guard.fail(window,stage,why);};
            if(auto *search=d->findChild<QLineEdit*>("commandSearch")){
                auto *table=d->findChild<QTableWidget*>("commandResults");if(!table||(stage!=0&&stage!=7)){fail("unexpected command center phase");return;}
                if(stage==0){search->setText("git log --unknown");if(table->rowCount()!=0){fail("unknown command matched an executable route");return;}
                    search->setText("GD-008");if(table->rowCount()!=1||!table->item(0,0)||table->item(0,0)->text()!="git bisect"){fail("actual GD008 command center entry missing");return;}
                    search->setText("GD-234");if(table->rowCount()!=1||!table->item(0,1)||!table->item(0,1)->text().contains(QStringLiteral("固定只读日志"))||window.id_!=firstRequest){fail("actual GD234 route or no-execution boundary mismatch");return;}
                }else{search->setText("GD-002");if(table->rowCount()!=1||!table->item(0,1)||table->item(0,1)->text()!=QStringLiteral("工作区")){fail("actual GD002 workspace route missing");return;}stage=8;}
                guard.click(window,stage,d,QStringLiteral("打开业务入口"));return;
            }
            if(auto *raw=d->findChild<QTextEdit*>("advancedArgRows")){
                const QString args=stage==0?validArgs:stage==1?emptyArgs:stage==4?invalidArgs:QString();
                if(args.isEmpty()){fail("unexpected advanced parameter phase");return;}raw->setPlainText(args);auto *table=d->findChild<QTableWidget*>("advancedArgTable");auto *run=d->findChild<QPushButton*>("advancedRun");
                const auto count=stage==4?6:5;if(!table||table->rowCount()!=count||!table->item(count-1,2)||table->item(count-1,2)->text()!=args.section('\n',count-1)||table->item(2,2)->text()!="--max-count=3"||!run||!run->isEnabled()){fail("actual parameter order, limit and atomic path mismatch");return;}
                if(stage==0){bool copied=false;for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("复制原始参数（逐行）")){button->click();copied=QApplication::clipboard()->text()==args;break;}
                    if(!copied||!window.querySessions_.empty()||window.id_!=firstRequest){fail("copy incorrectly executed a query or altered parameter boundaries");return;}}
                if(stage==1)stage=2;else if(stage==4)stage=5;guard.post(window,stage,run,"click");return;
            }
            if(auto *audit=d->findChild<QTableWidget*>("taskAuditTable")){
                int count=0,row=-1;for(int i=0;i<audit->rowCount();i++)if(audit->item(i,1)&&audit->item(i,1)->text()==QStringLiteral("高级只读日志查询")){
                    ++count;row=i;valid &= audit->item(i,2)&&audit->item(i,2)->text()==QStringLiteral("请求完成");}
                if(stage!=3||count!=2||row<0||!valid){fail("actual two completed scoped log audit records absent");return;}audit->setCurrentCell(row,0);audit->selectRow(row);
                for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("复制脱敏记录")){button->click();const auto copied=QApplication::clipboard()->text();auditCopied=!copied.isEmpty()&&!copied.contains("FLOW12_PRIVATE_CANARY")&&!copied.contains("docs/export plan.md")&&!copied.contains(root_);break;}
                if(!auditCopied){fail("redacted audit copy exposed private data or was empty");return;}stage=4;guard.post(window,stage,d,"reject");return;
            }
            auto *list=d->findChild<QListWidget*>("terminalSessions");auto *out=d->findChild<QTextEdit*>("terminalOutputText");auto *state=d->findChild<QLabel*>("terminalExitStatus");auto *info=d->findChild<QLabel*>("terminalSessionInfo");
            if(!list||!out||!state||!info||!out->isReadOnly()){fail("actual read-only query output dialog absent");return;}
            auto selected=[&](int row){return row>=0&&list->count()>row&&window.querySessions_.size()>row&&list->item(row)->data(Qt::UserRole).toULongLong()==window.querySessions_[row].id&&info->text().contains(QString::number(window.querySessions_[row].id))&&info->text().contains(QString::fromStdString(window.repo_.head_ref()));};
            if(stage==0){firstOutput=out->toPlainText();if(list->count()!=1||!selected(0)||!state->text().contains(QStringLiteral("退出码：0"))||!firstOutput.contains("advanced path fixture three")||!firstOutput.contains("advanced path fixture two")||firstOutput.contains("advanced path fixture one")||firstOutput.contains("FLOW12_PRIVATE_CANARY")){fail("actual first bounded redacted native log mismatch");return;}stage=1;guard.post(window,stage,d,"reject");return;}
            if(stage==2){if(!lateSuppressed){fail("late result opened stale output view");return;}if(list->count()!=2){fail("two independent retained sessions absent");return;}
                list->setCurrentRow(1);secondOutput=out->toPlainText();if(!selected(1)||!state->text().contains(QStringLiteral("退出码：0"))||secondOutput.contains("advanced path fixture")){fail("empty second session mismatch");return;}
                list->setCurrentRow(0);if(!selected(0)||out->toPlainText()!=firstOutput){fail("switching session changed native output");return;}
                list->setCurrentRow(1);if(!selected(1)||out->toPlainText()!=secondOutput){fail("returning to second session mixed output");return;}stage=3;guard.click(window,stage,d,QStringLiteral("操作日志（查询记录）"));return;
            }
            if(stage==5){unknownRefused=list->count()==3&&selected(2)&&state->text().contains(QStringLiteral("未收到进程退出码"))&&out->toPlainText().contains(QStringLiteral("不会执行或转交 Shell"))&&!window.querySessions_[2].result.has_value()&&window.querySessions_[2].finished;
                if(!unknownRefused){fail("unsupported parameter falsely reported process execution");return;}stage=6;guard.post(window,stage,d,"reject");return;}
            if(stage==6){if(list->count()!=3){fail("retained three session records absent");return;}list->setCurrentRow(0);if(out->toPlainText()!=firstOutput||!selected(0)){fail("refused query overwrote first output");return;}list->setCurrentRow(1);if(out->toPlainText()!=secondOutput||!selected(1)){fail("refused query overwrote second output");return;}stage=7;guard.click(window,stage,d,QStringLiteral("返回图形界面并刷新"));return;}
            fail("unexpected terminal observation phase");
        });
        auto start=[&](QPushButton *button){guard.begin();timer.start();guard.post(window,stage,button,"click");};
        start(command);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        // Test-level synchronous entry returns after its queued modal accept,
        // with the real core request still in flight. Navigate before pumping
        // response events; the result is retained, never opens the old view.
        guard.begin();timer.start();entry->click();QVERIFY(stage==2&&window.active_);recent->click();QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
        QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(!window.active_&&window.querySessions_.size()==2&&window.querySessions_[1].finished),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));lateSuppressed=window.pages_->currentWidget()==window.recentPage_&&window.querySessions_[1].result.has_value();QVERIFY(lateSuppressed);
        start(terminal);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==4&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(auditCopied);
        start(entry);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==6&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(unknownRefused);
        using R=gitdock::v1::Request;int completed=0,rejected=0;for(const auto &r:window.core_.taskAudit().records())if(r.action==R::kAdvancedLog&&r.tree==scope){QVERIFY(!TaskAudit::redacted(r).contains("FLOW12_PRIVATE_CANARY"));QVERIFY(!TaskAudit::redacted(r).contains("docs/export plan.md"));if(r.state==TaskAudit::Completed)++completed;if(r.state==TaskAudit::Failed&&r.error==gitdock::v1::UNSUPPORTED)++rejected;}
        QCOMPARE(completed,2);QCOMPARE(rejected,1);
        const auto generation=window.generation_;start(terminal);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==7&&window.hasRepo_&&!window.active_&&window.generation_>generation),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));
        start(command);QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(stage==8&&!window.active_&&window.pages_->currentWidget()==window.workspacePage_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(valid&&!window.stagedList_.snapshot_id().empty()&&window.stagedList_.tree_id()==window.repo_.tree_id()&&window.repo_.tree_id()==tree);
        QVERIFY(std::any_of(window.stagedList_.files().begin(),window.stagedList_.files().end(),[](const auto &f){return f.path_key()=="focus.txt";}));
        QCOMPARE(window.querySessions_.size(),3);QVERIFY(window.querySessions_[0].id!=window.querySessions_[1].id&&window.querySessions_[1].id!=window.querySessions_[2].id);
        QVERIFY(window.querySessions_[0].result.has_value()&&window.querySessions_[1].result.has_value()&&!window.querySessions_[2].result.has_value());
        QCOMPARE(window.querySessions_[0].args,validArgs.split('\n'));QCOMPARE(window.querySessions_[0].result->argument_count(),5u);QCOMPARE(window.querySessions_[0].result->stdout_lines(),3u);QVERIFY(window.querySessions_[0].result->output_redacted());
        QCOMPARE(window.querySessions_[1].result->stdout_lines(),0u);QCOMPARE(snapshot(),before);
    }

    void advancedLogLateSessionRetainsResultWithoutOpeningOldView(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);auto *entry=window.findChild<QPushButton*>("advancedLogButton");QVERIFY(entry);
        bool oldDialog=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){
                if(auto *raw=d->findChild<QTextEdit*>("advancedArgRows")){raw->setPlainText("log\n--oneline\n--max-count=3\n--\nfocus.txt");d->accept();}
                else if(d->findChild<QListWidget*>("terminalSessions")){oldDialog=true;d->reject();}
            }
        });
        timer.start();entry->click();for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){b->click();break;}
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.querySessions_.size()==1&&window.querySessions_[0].finished,30000);
        timer.stop();QVERIFY(!oldDialog&&window.querySessions_[0].result.has_value());QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
    }

    void internalComponentDiagnosticsRealViews_data(){
        QTest::addColumn<QString>("format");for(auto f:{"sha1","sha256"})QTest::newRow(f)<<QString::fromLatin1(f);
    }
    void internalComponentDiagnosticsRealViews(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QVERIFY(git({"config","core.fsmonitor","false"}));QVERIFY(git({"config","credential.helper","cache --timeout=720"}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),config=read(".git/config");
        auto *entry=window.findChild<QPushButton*>("internalComponentsButton");QVERIFY(entry);
        int selected=0,shown=0;bool valid=true,plain=false,timeout=false,disabled=false;MaintenanceCaptureDriver guard;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{auto *d=guard.next(window,selected);if(!d)return;
            auto fail=[&](const QString &why){guard.fail(window,selected,why);};
            if(auto *list=d->findChild<QListWidget*>("internalComponentList")){
                list->setCurrentRow(selected);
                if(selected==12){auto *edit=d->findChild<QTextEdit*>("componentMessageTemplate");if(!edit){fail("actual fixed message template input absent");return;}edit->setPlainText("branch ${branch}; $HOME");}
                guard.post(window,selected,d,"accept");return;
            }
            auto *table=d->findChild<QTableWidget*>("componentObservations");auto *primary=d->findChild<QPushButton*>("componentPrimary");valid &= table&&table->rowCount()>=3&&primary;
            if(!valid){fail("actual internal component controls absent");return;}
            if(selected==4)valid &= table->item(1,1)&&table->item(1,1)->text().contains(QStringLiteral("禁用"));
            if(selected==8)timeout=table->item(2,1)&&table->item(2,1)->text().contains("720");
            if(selected==10)disabled=primary&&!primary->isEnabled();
            if(selected==12){auto *preview=d->findChild<QTextEdit*>("componentMessagePreview");QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
                plain=preview&&preview->isReadOnly()&&preview->toPlainText()=="branch main; $HOME"&&labels.contains("GD-200")&&labels.contains("sh-i18n--envsubst")&&table->rowCount()==4&&table->item(1,1)&&table->item(1,1)->text()=="branch"&&table->item(2,1)&&table->item(2,1)->text()=="main"&&table->item(3,1)&&table->item(3,1)->text().contains(QStringLiteral("不读取环境值"));
                if(!plain){fail("actual fixed allowlisted message substitution mismatch");return;}if(!guard.capture(window,selected,d,"GD-200"))return;}
            ++shown;guard.post(window,selected,d,"reject");
        });
        for(selected=0;selected<14;++selected){guard.begin();timer.start();guard.post(window,selected,entry,"click");QTRY_VERIFY_WITH_TIMEOUT(!guard.problem.isEmpty()||(shown==selected+1&&!window.active_),35000);timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));}
        QVERIFY(guard.captures.contains("GD-200"));
        timer.stop();QVERIFY(valid&&plain&&timeout&&disabled);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/config"),config);
    }


    void internalComponentActualNavigation(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *entry=window.findChild<QPushButton*>("internalComponentsButton");QVERIFY(entry);
        const auto index=read(".git/index"),head=read(".git/HEAD");
        int selected=0,shown=0;bool valid=true;QStringList routeFailures;
        const auto tree=window.repo_.tree_id();const auto fixedHead=QString::fromStdString(window.repo_.head_oid());
        auto requireRoute=[&](bool ok,const QString &message){if(!ok){valid=false;routeFailures<<QStringLiteral("GD-%1: %2").arg(188+selected).arg(message);}};
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *list=d->findChild<QListWidget*>("internalComponentList")){list->setCurrentRow(selected);d->accept();return;}
            if(auto *primary=d->findChild<QPushButton*>("componentPrimary")){requireRoute(primary->isEnabled(),QStringLiteral("primary disabled"));if(primary->isEnabled())primary->click();else d->reject();return;}
            if(auto *end=d->findChild<QSpinBox*>("componentBlameEnd")){
                end->setValue(2);bool clicked=false;for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("读取选定行")){clicked=true;button->click();break;}
                requireRoute(clicked,QStringLiteral("missing real blame read action"));if(!clicked)d->reject();return;
            }
            QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();
            if(selected==2){
                QTableWidget *origins=nullptr,*annotations=nullptr;
                for(auto *t:d->findChildren<QTableWidget*>()){if(t->columnCount()==6)origins=t;else if(t->columnCount()==3)annotations=t;}
                bool exact=origins&&origins->rowCount()>=1&&origins->item(0,0)&&origins->item(0,0)->text().startsWith("1");
                if(origins)for(int i=0;i<origins->rowCount();++i)exact &= origins->item(i,5)&&origins->item(i,5)->toolTip()==fixedHead;
                exact &= annotations&&annotations->rowCount()==2&&annotations->item(0,1)&&annotations->item(0,1)->text()=="head"&&annotations->item(1,1)&&annotations->item(1,1)->text()=="keep";
                requireRoute(d->windowTitle()==QStringLiteral("固定提交行归属")&&exact&&labels.contains(fixedHead),QStringLiteral("wrong blame dialog or exact fixture content: %1").arg(d->windowTitle()));
            }else if(selected==0||selected==13)requireRoute(false,QStringLiteral("unexpected modal instead of real structure page: %1").arg(d->windowTitle()));
            else if(selected==1)requireRoute(d->windowTitle()==QStringLiteral("仓库完整性 · 待运行")&&labels.contains(QStringLiteral("未执行任何校验")),QStringLiteral("wrong pending integrity view: %1").arg(d->windowTitle()));
            else if(selected==11){
                // GD199 navigates to GD018, whose actual modal title is
                // "版本与环境"; "环境与版本诊断" is the sidebar button, not
                // the modal. Require actual cached provider/scope controls
                // and prove opening this view did not trigger a new probe.
                auto *path=d->findChild<QLineEdit*>("envGitPath");auto *status=d->findChild<QLabel*>("envStatus");
                auto *check=d->findChild<QPushButton*>("envRecheck");auto *table=d->findChild<QTableWidget*>("envCapabilities");auto *raw=d->findChild<QPushButton*>("envRaw");
                requireRoute(d->objectName()=="environmentDialog"&&d->windowTitle()==QStringLiteral("版本与环境")&&path&&path->text()==window.observedGitPath_&&
                    status&&status->text().contains(QStringLiteral("独立核心"))&&check&&check->isEnabled()&&table&&table->rowCount()==0&&table->columnCount()==3&&
                    raw&&!raw->isEnabled()&&window.handshaken_&&window.repo_.tree_id()==tree,QStringLiteral("wrong environment modal/provider/read-only state: %1").arg(d->windowTitle()));
            }else if(selected==7){
                auto *table=d->findChild<QTableWidget*>();
                requireRoute(d->windowTitle()==QStringLiteral("固定 HEAD 子模块记录")&&table&&table->rowCount()==0&&table->columnCount()==2&&labels.contains(fixedHead),
                    QStringLiteral("wrong fixed HEAD empty gitlink view: %1").arg(d->windowTitle()));
            }else requireRoute(false,QStringLiteral("unexpected modal: %1").arg(d->windowTitle()));
            ++shown;d->reject();
        });
        timer.start();
        for(int id:{0,1,13,11,7}){
            selected=id;const int initialShown=shown;entry->click();
            if(id==0||id==13){
                // GD013 was promoted from a repository overview modal to a
                // real main stack page. Require its fresh native structure
                // response, not the obsolete dialog title.
                QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.pages_->currentWidget()==window.structurePage_&&window.structurePanel_,30000);
                auto *t=window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");
                QVERIFY(t&&t->rowCount()==8&&t->columnCount()==3);
                QVERIFY(window.structureStatus_->text().contains(QStringLiteral("已重新核对真实仓库路径")));
                QCOMPARE(t->item(5,1)->text(),QString::fromStdString(window.repo_.object_format()));
                QVERIFY(!t->item(0,1)->text().isEmpty()&&!t->item(1,1)->text().isEmpty()&&!t->item(2,1)->text().isEmpty());
                QCOMPARE(shown,initialShown);
            }else{
                QTRY_COMPARE_WITH_TIMEOUT(shown,initialShown+1,30000);QTRY_VERIFY(!window.active_);
            }
        }
        window.historyNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        if(window.detailOid_.isEmpty()){window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);}
        QVERIFY(window.files_->rowCount()>0);window.files_->selectRow(0);
        selected=2;int goal=shown+1;entry->click();QTRY_COMPARE_WITH_TIMEOUT(shown,goal,30000);QTRY_VERIFY(!window.active_);
        // GD191 returns to a newly queried snapshot-bound staged diff.
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.stagedFiles_->rowCount()>0,30000);
        window.stagedFiles_->selectRow(0);selected=3;entry->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.pages_->currentWidget()==window.previewPage_,30000);
        QCOMPARE(window.previewPath_,QByteArray("focus.txt"));
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        selected=4;entry->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.pages_->currentWidget()==window.workspacePage_,30000);
        timer.stop();QVERIFY2(valid,qPrintable(routeFailures.join(QStringLiteral("\n"))));QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);
    }

    void internalComponentRetainedReportModuleAndCacheNoRerun(){
        // Native disposable fixture: two actual committed gitlinks, and an
        // explicit direct cache helper configuration (never invoke it).
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"update-index","--add","--cacheinfo","160000,"+base+",module-a"}));
        QVERIFY(git({"update-index","--add","--cacheinfo","160000,"+base+",module-b"}));
        QVERIFY(git({"commit","-qm","two module records"}));
        QVERIFY(git({"config","credential.helper","cache --timeout=731"}));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *entry=window.findChild<QPushButton*>("internalComponentsButton");QVERIFY(entry);
        const auto index=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),config=read(".git/config"),work=read("focus.txt");
        const auto tree=window.repo_.tree_id();int integrityReplies=0,moduleReplies=0,diagnosticReplies=0,stage=0,screen=-1;
        bool valid=true,moduleCaptured=false;QString problem;QPointer<QDialog> acted;QTimer timer;timer.setInterval(10);
        QObject::connect(&window.core_,&CoreClient::response,&window,[&](const gitdock::v1::Response &r){
            if(r.has_maintenance_integrity())++integrityReplies;if(r.has_submodule_list())++moduleReplies;if(r.has_component_diagnostic())++diagnosticReplies;
        });
        auto fail=[&](const QString &why){valid=false;problem=why;if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();};
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            if(auto *list=d->findChild<QListWidget*>("internalComponentList")){if(screen<0){fail("unexpected picker");return;}list->setCurrentRow(screen-188);d->accept();return;}
            if(auto *primary=d->findChild<QPushButton*>("componentPrimary")){if(!primary->isEnabled()){fail("expected enabled component route");return;}primary->click();return;}
            if(auto *reports=d->findChild<QListWidget*>("componentIntegrityReports")){
                auto *open=d->findChild<QPushButton*>("componentIntegrityOpen");if(stage!=1||reports->count()!=1||!open){fail("missing exact existing report");return;}
                reports->setCurrentRow(0);open->click();return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("maintenanceIntegrityRows")){
                const bool historical=d->findChild<QLabel*>("componentHistoricalIntegrity")!=nullptr;
                if(stage==0&&!historical){++stage;d->reject();return;}
                if(stage==1&&historical){
                    if(window.componentIntegrityReports_.size()!=1||rows->rowCount()!=window.componentIntegrityReports_.front().data.rows_size()){fail("retained report rows mismatch");return;}
                    for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("重新检查")&&b->isEnabled()){fail("historical report can rerun");return;}
                    ++stage;d->reject();return;
                }
                fail("wrong integrity history mode");return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("componentSubmoduleRows")){
                if(rows->rowCount()!=2||!rows->item(1,0)||rows->item(1,0)->text()!="module-b"||rows->item(1,1)->text()!=base){fail("actual gitlink rows mismatch");return;}
                if(stage==2){rows->setCurrentCell(1,0);rows->selectRow(1);moduleCaptured=captureCommonFixture(d,"GD-054");++stage;d->reject();return;}
                if(stage==3&&rows->currentRow()==1&&!rows->selectedItems().isEmpty()){++stage;d->reject();return;}
                fail("wrong selected module");return;
            }
            if(auto *status=d->findChild<QLabel*>("componentCacheStatus")){
                auto *time=d->findChild<QLabel*>("componentCacheTimeout");auto *scope=d->findChild<QLabel*>("componentCacheScope");
                if(stage!=4||!time||!scope||!time->text().contains("731")||!scope->text().contains(QStringLiteral("直接仓库"))||!status->text().contains(QStringLiteral("未知"))){fail("cache settings observation mismatch");return;}
                ++stage;d->reject();return;
            }
            if(d->windowTitle()==QStringLiteral("仓库完整性 · 待运行")&&stage==5){++stage;d->reject();return;}
            fail("unexpected retained component modal "+d->windowTitle());
        });
        timer.start();
        window.historyNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        window.maintenanceIntegrity_->click();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==1&&!window.active_),30000);QVERIFY2(valid,qPrintable(problem));
        QCOMPARE(integrityReplies,1);QCOMPARE(window.componentIntegrityReports_.size(),1);
        screen=189;entry->click();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==2&&!window.active_),30000);QVERIFY2(valid,qPrintable(problem));QCOMPARE(integrityReplies,1);
        window.browseSubmodules();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==3&&!window.active_),30000);QVERIFY2(valid,qPrintable(problem));QCOMPARE(moduleReplies,1);QCOMPARE(window.componentModulePath_,QByteArray("module-b"));
        screen=195;entry->click();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==4&&!window.active_),30000);QVERIFY2(valid,qPrintable(problem));QCOMPARE(moduleReplies,1);
        screen=196;entry->click();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==5&&!window.active_),30000);QVERIFY2(valid,qPrintable(problem));
        QCOMPARE(diagnosticReplies,3);QCOMPARE(window.repo_.tree_id(),tree);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),work);
        // Even reopening the exact same pathname retires historical report
        // payloads and selected gitlink memory; no cross-context reuse.
        window.openTrusted(root_);QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QVERIFY(window.componentIntegrityReports_.isEmpty()&&!window.componentModules_.has_value()&&window.componentModulePath_.isEmpty());
        // Explicitly choose GD189 in the new context; it must be pending.
        screen=189;entry->click();QTRY_VERIFY_WITH_TIMEOUT(!valid||(stage==6&&!window.active_),30000);timer.stop();QVERIFY2(valid,qPrintable(problem));
        QCOMPARE(integrityReplies,1);QCOMPARE(moduleReplies,1);QVERIFY(moduleCaptured);
    }

    void internalComponentLateResultDoesNotReopen(){
        using namespace gitdock::v1;MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.historyNav_->click();window.componentSourcePage_=window.pages_->currentWidget();
        Request q;q.mutable_component_diagnostic()->set_screen(201);q.mutable_component_diagnostic()->set_tree_id(window.repo_.tree_id());
        bool modal=false;Response response;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){modal=true;d->reject();}});
        timer.start();connect(&window.core_,&CoreClient::response,&window,[&](const Response &r){if(!r.has_cancel())response=r;});
        window.queue({MainWindow::Kind::ComponentDiagnostic,std::move(q)});const auto id=window.active_->request.request_id();
        for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){b->click();break;}
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&response.request_id()==id,30000);timer.stop();QVERIFY(response.has_component_diagnostic()&&!modal);QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
    }

    void privateObjectsAndIndexRealDialogs(){
        auto env=fixtureGitEnvironment();
        auto object=[&](const QStringList &args){QProcess p;p.setProcessEnvironment(env);p.setWorkingDirectory(root_);p.start(git_,args);if(!fixtureNativeSucceeded(p))return QString();return QString::fromUtf8(p.readAllStandardOutput().trimmed());};
        const auto tree=object({"rev-parse","HEAD^{tree}"}),headBlob=object({"rev-parse","HEAD:focus.txt"}),stagedBlob=object({"rev-parse",":focus.txt"});const int width=read(".git/refs/heads/main").trimmed().size();
        QVERIFY(fixtureFullOid(tree.toLatin1(),width)&&fixtureFullOid(headBlob.toLatin1(),width)&&fixtureFullOid(stagedBlob.toLatin1(),width));
        QProcess mktree;mktree.setProcessEnvironment(env);mktree.setWorkingDirectory(root_);mktree.start(git_,{"mktree"});QVERIFY(mktree.waitForStarted(15000));const auto nativeTreeInput=("100644 blob "+stagedBlob+"\tnewname\n").toUtf8();QCOMPARE(mktree.write(nativeTreeInput),qint64(nativeTreeInput.size()));mktree.closeWriteChannel();QVERIFY(fixtureNativeSucceeded(mktree));QCOMPARE(mktree.exitCode(),0);const auto targetTree=QString::fromUtf8(mktree.readAllStandardOutput().trimmed());QVERIFY(fixtureFullOid(targetTree.toLatin1(),width));
        QProcess hashTree;hashTree.setProcessEnvironment(env);hashTree.setWorkingDirectory(root_);hashTree.start(git_,{"hash-object","-t","tree","--stdin"});QVERIFY(hashTree.waitForStarted(15000));QByteArray treeBytes("100644 focus.txt",16);treeBytes.append('\0');treeBytes.append(QByteArray::fromHex(stagedBlob.toLatin1()));QCOMPARE(hashTree.write(treeBytes),qint64(treeBytes.size()));hashTree.closeWriteChannel();QVERIFY(fixtureNativeSucceeded(hashTree));QCOMPARE(hashTree.exitCode(),0);const QString expectedIndexTree=QString::fromUtf8(hashTree.readAllStandardOutput().trimmed());QVERIFY(fixtureFullOid(expectedIndexTree.toLatin1(),width));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());const auto before=read(".git/index");int stage=0;QString problem;QPointer<QDialog> acted;QSet<QString> captures;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.isValid()&&deadline.elapsed()>25000)problem="private object fixture watchdog: "+fixtureModalState(window,stage);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,stage);unwindFixtureModals();};
            auto done=[&](const char *slot){if(!postModal(d,slot))fail("cannot queue actual object dialog closure");};
            auto click=[&](const QString &text){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==text&&b->isEnabled()){if(!postModal(b,"click"))fail("cannot queue object action");return;}fail("missing enabled actual object action: "+text);};
            auto capture=[&](const QString &screen){if(captures.contains(screen)||!captureCommonFixture(d,screen)){fail("actual object capture failed: "+screen);return false;}captures.insert(screen);return true;};
            if(auto *input=d->findChild<QLineEdit*>("indexObjectInput")){input->setText(stage==0?"focus.txt":tree);done("accept");return;}
            if(auto *input=d->findChild<QTextEdit*>("privateExportInput")){auto *consent=d->findChild<QCheckBox*>("privateExportConfirm");if(!consent){fail("missing export consent control");return;}input->setPlainText(stage==3?"focus.txt":headBlob);consent->setChecked(true);done("accept");return;}
            if(auto *input=d->findChild<QTextEdit*>("treeConstructInput")){input->setPlainText("100644 "+headBlob+"\tprivate-name");done("accept");return;}
            if(auto *input=d->findChild<QLineEdit*>("constructObject")){auto *extra=d->findChild<QLineEdit*>("constructExtra");auto *message=d->findChild<QTextEdit*>("constructMessage");if(!extra||!message){fail("missing construction input");return;}input->setText(stage==6?tree:head);extra->setText(stage==6?head:QStringLiteral("private-tag"));message->setPlainText("private fixture");done("accept");return;}
            if(auto *input=d->findChild<QLineEdit*>("treeDiffLeft")){if(stage==9){auto *right=d->findChild<QLineEdit*>("treeDiffRight");if(!right){fail("missing fixed comparison target");return;}input->setText(tree);right->setText(targetTree);}done("accept");return;}
            if(auto *input=d->findChild<QTextEdit*>("objectPairInput")){input->setPlainText(headBlob+" "+stagedBlob+"\tfocus.txt");done("accept");return;}
            if(auto *table=d->findChild<QTableWidget*>("indexObjectRows")){
                auto *status=d->findChild<QLabel*>("indexObjectStatus");const bool row=table->rowCount()==1&&table->columnCount()==4&&table->item(0,0)&&table->item(0,1)&&table->item(0,2)&&table->item(0,3)&&table->item(0,0)->text()=="focus.txt"&&table->item(0,1)->text()=="0";
                if(stage==0&&row&&table->item(0,2)->text()=="100755")stage++;
                else if(stage==1&&row&&status&&status->text().contains(QStringLiteral("已载入独立临时索引"))&&status->text().contains(tree)&&table->item(0,2)->text()=="100644"&&table->item(0,3)->text()==headBlob){if(!capture("GD-100"))return;stage++;}
                else if(stage==2&&row&&status&&status->text().contains(QStringLiteral("已生成私有树对象"))&&status->text().contains(expectedIndexTree)&&table->item(0,2)->text()=="100644"&&table->item(0,3)->text()==stagedBlob){if(!capture("GD-101"))return;stage++;}
                else{fail("actual private index result mismatch");return;}done("accept");return;
            }
            if(auto *path=d->findChild<QLineEdit*>("privateExportPath")){
                QFile file(stage==3?QDir(path->text()).filePath("focus.txt"):path->text());
                if((stage==3||stage==4)&&file.open(QIODevice::ReadOnly)&&file.readAll()==(stage==3?QByteArray("index\nkeep\n"):QByteArray("head\nkeep\n")))stage++;else{fail("actual private exported bytes mismatch");return;}done("accept");return;
            }
            if(auto *id=d->findChild<QLineEdit*>("treeConstructOid")){if(stage==5&&!id->text().isEmpty())stage++;else{fail("actual tree construction result mismatch");return;}done("reject");return;}
            if(auto *id=d->findChild<QLineEdit*>("commitConstructOid")){if((stage==6||stage==7)&&!id->text().isEmpty())stage++;else{fail("actual object construction result mismatch");return;}done("reject");return;}
            if(auto *table=d->findChild<QTableWidget*>("treeDiffRows")){
                auto *status=d->findChild<QLabel*>("treeDiffStatus");
                if(stage==8&&table->rowCount()==1&&table->item(0,0)&&table->item(0,0)->text()=="focus.txt"&&status&&status->text().contains(tree)){
                    if(auto *patch=d->findChild<QTextEdit*>("treeDiffPatch")){if(!patch->isReadOnly()||!patch->toPlainText().contains("+index")||patch->toPlainText().contains("worktree")){fail("actual staged patch mismatch");return;}if(!capture("GD-107"))return;stage++;done("reject");return;}
                    table->setCurrentCell(0,0);click(QStringLiteral("查看差异块"));return;
                }
                if((stage==9||stage==10)&&table->rowCount()==2&&table->columnCount()==4&&status&&status->text().contains(tree)&&status->text().contains(targetTree)){
                    QMap<QString,QString> paths;for(int i=0;i<2;i++){if(!table->item(i,0)||!table->item(i,1)){fail("tree comparison path/status absent");return;}paths.insert(table->item(i,0)->text(),table->item(i,1)->text());}
                    if(paths.size()!=2||paths.value("focus.txt")!=(stage==9?QStringLiteral("删除"):QStringLiteral("新增"))||paths.value("newname")!=(stage==9?QStringLiteral("新增"):QStringLiteral("删除"))){fail("actual ordered tree comparison mismatch");return;}
                    if(stage==9){if(!capture("GD-108"))return;stage++;click(QStringLiteral("交换两端"));return;}stage++;done("reject");return;
                }
                fail("tree/index result shape mismatch");return;
            }
            if(auto *table=d->findChild<QTableWidget*>("objectPairRows")){if(stage==11&&(table->rowCount()==1||table->rowCount()==0))stage++;else{fail("object pair result mismatch");return;}done("reject");return;}
            fail("unexpected object fixture modal");
        });
        timer.start();const char *names[]={"indexChmodButton","indexReadTreeButton","indexWriteTreeButton","indexExportButton","blobExtractButton","treeConstructButton","commitConstructButton","tagConstructButton","treeIndexCompareButton","treeCompareButton","objectPairDiffButton"};
        int expected=0;for(const auto *name:names){auto *action=window.findChild<QPushButton*>(name);QVERIFY(action);deadline.start();QVERIFY(postModal(action,"click"));expected+=QString::fromLatin1(name)=="treeCompareButton"?2:1;QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(stage==expected&&!window.active_),qPrintable(fixtureModalState(window,stage)),30000);QVERIFY2(problem.isEmpty(),qPrintable(problem));}
        timer.stop();QCOMPARE(captures,QSet<QString>({"GD-100","GD-101","GD-107","GD-108"}));window.findChild<QPushButton*>("worktreeIndexButton")->click();QTRY_VERIFY_WITH_TIMEOUT(window.pages_->currentWidget()==window.workspacePage_&&!window.active_,30000);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void presentationAndArchiveRealDialogs(){
        QVERIFY(git({"config","user.name","Fixture"}));QVERIFY(git({"config","user.email","fixture@example.invalid"}));
        auto env=fixtureGitEnvironment();
        QProcess tar;tar.setWorkingDirectory(root_);tar.setProcessEnvironment(env);tar.start(git_,{"archive","--format=tar","HEAD"});QVERIFY(fixtureNativeSucceeded(tar));QCOMPARE(tar.exitCode(),0);const auto bytes=tar.readAllStandardOutput();QVERIFY(bytes.size()>=1024);
        QProcess hash;hash.setWorkingDirectory(root_);hash.setProcessEnvironment(env);hash.start(git_,{"hash-object","-w","--stdin"});QVERIFY(hash.waitForStarted(15000));QCOMPARE(hash.write(bytes),qint64(bytes.size()));hash.closeWriteChannel();QVERIFY(fixtureNativeSucceeded(hash));QCOMPARE(hash.exitCode(),0);const QString blob=QString::fromUtf8(hash.readAllStandardOutput().trimmed());QVERIFY(fixtureFullOid(blob.toLatin1(),read(".git/refs/heads/main").trimmed().size()));
        QProcess probe;probe.setWorkingDirectory(root_);probe.setProcessEnvironment(env);probe.start(git_,{"format-rev","-h"});QVERIFY(probe.waitForFinished(15000));const bool native=(probe.readAllStandardOutput()+probe.readAllStandardError()).contains("git format-rev");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());const auto before=read(".git/index");
        int stage=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *input=d->findChild<QTextEdit*>("revisionFormatInput")){input->setPlainText("HEAD\nHEAD");d->findChild<QCheckBox*>("revisionFormatFull")->setChecked(true);d->accept();return;}
            if(d->findChild<QPushButton*>("identityVariableRun")){d->accept();return;}
            if(auto *url=d->findChild<QLineEdit*>("urlParseInput")){url->setText("https://user:fixture-secret@Git.Example.com/path?token=hidden");d->accept();return;}
            if(auto *input=d->findChild<QTextEdit*>("textColumnInput")){input->setPlainText("main\nvalue longer than configured width\nrelease");d->findChild<QSpinBox*>("textColumnWidth")->setValue(20);d->accept();return;}
            if(auto *input=d->findChild<QLineEdit*>("archiveOriginBlob")){input->setText(blob);d->accept();return;}
            if(auto *table=d->findChild<QTableWidget*>("revisionFormatRows")){
                if(stage==0&&((native&&table->rowCount()==2&&table->item(0,1)->text()==head)||(!native&&table->rowCount()==0)))stage++;d->accept();return;
            }
            if(auto *table=d->findChild<QTableWidget*>("identityVariableRows")){
                if(stage==1&&table->item(1,1)->text().contains(QStringLiteral("隐藏"))&&!table->item(1,1)->text().contains("@"))stage++;d->reject();return;
            }
            if(auto *host=d->findChild<QLineEdit*>("urlParsedHost")){if(stage==2&&host->text()=="git.example.com")stage++;d->accept();return;}
            if(auto *preview=d->findChild<QTextEdit*>("textColumnOutput")){if(stage==3&&preview->toPlainText().contains("value longer than configured width"))stage++;d->accept();return;}
            if(auto *id=d->findChild<QLineEdit*>("archiveOriginCommit")){if(stage==4&&id->text()==head)stage++;d->accept();return;}
            d->reject();
        });
        timer.start();
        int expected=0;for(const auto *name:{"revisionFormatButton","identityVariableButton","urlParseButton","textColumnButton","archiveOriginButton"}){
            auto *action=window.findChild<QPushButton*>(name);QVERIFY(action);action->click();++expected;QTRY_COMPARE_WITH_TIMEOUT(stage,expected,30000);QTRY_VERIFY(!window.active_);
            if(expected==3)QCOMPARE(QApplication::clipboard()->text(),QStringLiteral("git.example.com"));
            if(expected==4)QVERIFY(QApplication::clipboard()->text().contains("value longer than configured width"));
        }
        QTRY_VERIFY_WITH_TIMEOUT(window.detailOid_==head&&!window.active_,30000);timer.stop();QCOMPARE(read(".git/index"),before);
    }

    void revisionReviewSymbolicRangeAndResolveRealDialogs(){
        QVERIFY(git({"commit","-qm","second"}));QVERIFY(git({"branch","review","HEAD~1"}));QVERIFY(git({"tag","review","refs/heads/review"}));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid()),base=QString::fromStdString(window.model_.revision(1)->oid());const auto before=read(".git/index");
        int stage=0;bool capturedUpdate=false,capturedSymbolic=false,capturedRange=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *old=d->findChild<QLineEdit*>("refUpdateOld")){old->setText(base);d->findChild<QLineEdit*>("refUpdateTarget")->setText(head);d->accept();return;}
            if(auto *expr=d->findChild<QLineEdit*>("revisionExpression")){if(stage==4)expr->setText("review");d->accept();return;}
            if(d->findChild<QLineEdit*>("symbolicName")||d->findChild<QLineEdit*>("revisionRangeStart")){d->accept();return;}
            if(auto *status=d->findChild<QLabel*>("refUpdateReviewStatus")){
                bool disabled=false;for(auto *b:d->findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("未通过事务")))disabled=!b->isEnabled();
                if(stage==0&&status->text().contains(QStringLiteral("旧值匹配"))&&disabled){auto *rows=d->findChild<QTableWidget*>("refUpdateReviewRows");if(rows&&rows->rowCount()==4&&rows->item(0,1)->text()==base&&rows->item(1,1)->text()==base&&rows->item(2,1)->text()==head)capturedUpdate=captureCommonFixture(d,"GD-113");stage++;}d->reject();return;
            }
            if(auto *status=d->findChild<QLabel*>("symbolicStatus")){if(stage==1&&status->text().contains("main")&&status->text().contains(head)){auto *steps=d->findChild<QTableWidget*>("symbolicSteps");if(steps&&steps->rowCount()>0)capturedSymbolic=captureCommonFixture(d,"GD-114");stage++;}
                else if(stage==5&&status->text().contains(QStringLiteral("分离 HEAD"))&&status->text().contains(head))stage++;d->reject();return;}
            if(auto *field=d->findChild<QLineEdit*>("revisionResolvedOid")){
                if(stage==2&&field->isReadOnly()&&field->text()==base){stage++;d->accept();return;}
                if(stage==4&&field->text().isEmpty()){
                    auto *candidates=d->findChild<QListWidget*>("revisionCandidates");bool disabled=false;
                    for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("复制完整标识"))disabled=!b->isEnabled();
                    if(candidates&&candidates->count()==2&&disabled)stage++;
                }d->reject();return;
            }
            if(auto *table=d->findChild<QTableWidget*>("revisionRangeRows")){
                if(stage==3&&table->rowCount()==1&&table->item(0,0)->text()==head){stage++;table->setCurrentCell(0,0);if(table->item(0,1)->text()==base)capturedRange=captureCommonFixture(d,"GD-115");
                    for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("在提交图中查看")){b->click();return;}
                }d->reject();return;
            }
            d->reject();
        });
        timer.start();int expected=0;
        for(const auto *name:{"refUpdateReviewButton","symbolicQueryButton","revisionResolveButton","revisionRangeButton"}){
            auto *b=window.findChild<QPushButton*>(name);QVERIFY(b);b->click();++expected;QTRY_COMPARE_WITH_TIMEOUT(stage,expected,30000);QTRY_VERIFY(!window.active_);
        }
        QTRY_VERIFY_WITH_TIMEOUT(window.detailOid_==head&&!window.active_,30000);
        window.findChild<QPushButton*>("revisionResolveButton")->click();QTRY_COMPARE_WITH_TIMEOUT(stage,5,30000);QTRY_VERIFY(!window.active_);
        QVERIFY(write(".git/HEAD",(head+"\n").toUtf8()));
        window.findChild<QPushButton*>("symbolicQueryButton")->click();QTRY_COMPARE_WITH_TIMEOUT(stage,6,30000);QTRY_VERIFY(!window.active_);timer.stop();QVERIFY(capturedUpdate&&capturedSymbolic&&capturedRange);
        const auto previousId=window.id_;
        QTimer::singleShot(0,&window,[]{if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget()))d->reject();});
        window.findChild<QPushButton*>("refUpdateReviewButton")->click();QCOMPARE(window.id_,previousId);QVERIFY(!window.active_);
        QCOMPARE(QApplication::clipboard()->text(),base);QCOMPARE(read(".git/index"),before);
        QCOMPARE(read(".git/refs/heads/review"),(base+"\n").toUtf8());
    }

    void referenceDiagnosticsRealDialogs(){
        QVERIFY(git({"branch","merged","refs/heads/main"}));QVERIFY(git({"tag","main","refs/heads/main"}));
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);const auto before=read(".git/index");
        const auto head=QString::fromStdString(window.repo_.head_oid());int stage=0;bool verifierAvailable=false,capturedLookup=false,capturedEnumerate=false;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.isValid()&&deadline.elapsed()>25000)problem="ref diagnostic watchdog: "+fixtureModalState(window,stage);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,stage);unwindFixtureModals();};
            auto close=[&]{if(!postModal(d,"accept"))fail("cannot queue reference dialog acceptance");};
            if(d->findChild<QCheckBox*>("refStorageStrict")){close();return;}
            if(auto *state=d->findChild<QLabel*>("refStorageStatus")){
                if(stage==0){verifierAvailable=state->text().contains(QStringLiteral("通过"));if(verifierAvailable||state->text().contains(QStringLiteral("不可用")))stage++;else{fail("actual verifier state mismatch");return;}}
                else if(stage==1&&(!verifierAvailable||state->text().contains(QStringLiteral("失败"))))stage++;else{fail("actual broken-reference verifier state mismatch");return;}
                close();return;
            }
            if(auto *name=d->findChild<QLineEdit*>("refLookupName")){
                auto *exact=d->findChild<QCheckBox*>("refLookupExact"),*merged=d->findChild<QCheckBox*>("refLookupMerged");if(!exact||!merged){fail("actual ref query controls absent");return;}
                if(stage==2){name->setText("refs/heads/main");exact->setChecked(true);}
                else if(stage==3){name->setText("main");exact->setChecked(false);}
                else if(stage==4){name->setText("refs/heads/");merged->setChecked(true);}else{fail("unexpected ref lookup stage");return;}
                close();return;
            }
            if(auto *table=d->findChild<QTableWidget*>("refLookupRows")){
                if(table->columnCount()!=5){fail("actual reference result table shape");return;}QSet<QString> refs;
                for(int i=0;i<table->rowCount();i++){if(!table->item(i,0)||!table->item(i,1)||!table->item(i,2)||table->item(i,1)->text()!=head||table->item(i,2)->text()!=QStringLiteral("命中")){fail("actual ref name/object/status mismatch");return;}refs.insert(table->item(i,0)->text());}
                if(stage==2&&d->windowTitle()==QStringLiteral("查找本地引用结果")&&table->rowCount()==1&&refs==QSet<QString>({"refs/heads/main"})){capturedLookup=captureCommonFixture(d,"GD-112");if(!capturedLookup){fail("GD112 source capture failed");return;}stage++;}
                else if(stage==3&&table->rowCount()==2&&refs==QSet<QString>({"refs/heads/main","refs/tags/main"}))stage++;
                else if(stage==4&&d->windowTitle()==QStringLiteral("遍历引用结果")&&table->rowCount()==2&&refs==QSet<QString>({"refs/heads/main","refs/heads/merged"})){capturedEnumerate=captureCommonFixture(d,"GD-111");if(!capturedEnumerate){fail("GD111 source capture failed");return;}stage++;}
                else{fail("actual reference result set mismatch");return;}close();return;
            }
            fail("unexpected reference diagnostic modal");
        });
        auto *storage=window.findChild<QPushButton*>("refStorageButton"),*lookup=window.findChild<QPushButton*>("refLookupButton"),*enumerate=window.findChild<QPushButton*>("refEnumerateButton");QVERIFY(storage&&lookup&&enumerate);
        auto queueAction=[&](QPushButton *action){deadline.start();return postModal(action,"click");};timer.start();QVERIFY(queueAction(storage));QTRY_VERIFY_WITH_TIMEOUT(!problem.isEmpty()||(stage==1&&!window.active_),30000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(write(".git/refs/heads/broken","password=fixture-hidden\n"));QVERIFY(queueAction(storage));QTRY_VERIFY_WITH_TIMEOUT(!problem.isEmpty()||(stage==2&&!window.active_),30000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(QFile::remove(QDir(root_).filePath(".git/refs/heads/broken")));QVERIFY(queueAction(lookup));QTRY_VERIFY_WITH_TIMEOUT(!problem.isEmpty()||(stage==3&&!window.active_),30000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(queueAction(lookup));QTRY_VERIFY_WITH_TIMEOUT(!problem.isEmpty()||(stage==4&&!window.active_),30000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(queueAction(enumerate));QTRY_VERIFY_WITH_TIMEOUT(!problem.isEmpty()||(stage==5&&!window.active_),30000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(capturedLookup&&capturedEnumerate);QCOMPARE(read(".git/index"),before);
    }

    void formalObjectQueriesDiscardLateRealResults(){
        using namespace gitdock::v1;using Kind=MainWindow::Kind;
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto tree=window.repo_.tree_id(),head=window.repo_.head_oid();const auto before=read(".git/index");
        QPushButton *recent=nullptr;for(auto *b:window.findChildren<QPushButton*>())if(b->text().contains(QStringLiteral("最近仓库"))){recent=b;break;}QVERIFY(recent);
        bool popup=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){popup=true;d->reject();}
        });
        timer.start();Response observed;connect(&window.core_,&CoreClient::response,&window,[&](const Response &r){if(!r.has_cancel())observed=r;});
        auto leave=[&](Kind kind,Request req,Response::ResultCase expected){
            window.historyNav_->click();observed.Clear();popup=false;window.queue({kind,std::move(req)});
            const auto id=window.active_->request.request_id();recent->click();
            QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&observed.request_id()==id,30000);
            QCOMPARE(observed.result_case(),expected);QVERIFY(window.hasRepo_&&!popup);
            QCOMPARE(window.repo_.tree_id(),tree);QCOMPARE(window.pages_->currentWidget(),window.recentPage_);
        };
        {Request r;auto *q=r.mutable_ref_name_check();q->set_tree_id(tree);q->set_name("feature/new");q->set_branch(true);leave(Kind::RefNameCheck,std::move(r),Response::kRefNameCheck);}
        {Request r;auto *q=r.mutable_file_hash();q->set_tree_id(tree);q->set_path_key("focus.txt");q->set_confirm_raw(true);q->set_committed_only(true);leave(Kind::FileHash,std::move(r),Response::kFileHash);}
        {Request r;auto *q=r.mutable_index_inspect();q->set_tree_id(tree);leave(Kind::IndexInspect,std::move(r),Response::kIndexInspect);}
        {Request r;auto *q=r.mutable_object_inspect();q->set_tree_id(tree);q->set_oid(head);leave(Kind::ObjectInspect,std::move(r),Response::kObjectInspect);}
        {Request r;auto *q=r.mutable_ref_storage();q->set_tree_id(tree);q->set_strict(true);leave(Kind::RefStorage,std::move(r),Response::kRefStorage);}
        {Request r;auto *q=r.mutable_ref_lookup();q->set_tree_id(tree);q->set_name("refs/heads/main");q->set_exact(true);leave(Kind::RefLookup,std::move(r),Response::kRefLookup);}
        {Request r;auto *q=r.mutable_symbolic_query();q->set_tree_id(tree);q->set_name("HEAD");q->set_recursive(true);leave(Kind::SymbolicQuery,std::move(r),Response::kSymbolicQuery);}
        {Request r;auto *q=r.mutable_revision_resolve();q->set_tree_id(tree);q->set_expression("HEAD");q->set_expected_type("commit");leave(Kind::RevisionResolve,std::move(r),Response::kRevisionResolve);}
        {Request r;auto *q=r.mutable_revision_range();q->set_tree_id(tree);q->set_start("HEAD");q->set_end("HEAD");q->set_limit(100);leave(Kind::RevisionRange,std::move(r),Response::kRevisionRange);}
        {Request r;auto *q=r.mutable_ref_update_review();q->set_tree_id(tree);q->set_name("refs/heads/main");q->set_expected_old(head);q->set_target_oid(head);leave(Kind::RefUpdateReview,std::move(r),Response::kRefUpdateReview);}
        {Request r;auto *q=r.mutable_revision_format();q->set_tree_id(tree);q->add_revisions("HEAD");leave(Kind::RevisionFormat,std::move(r),Response::kRevisionFormat);}
        {Request r;r.mutable_identity_variable()->set_tree_id(tree);leave(Kind::IdentityVariable,std::move(r),Response::kIdentityVariable);}
        {Request r;auto *q=r.mutable_text_presentation();q->set_tree_id(tree);q->set_mode("column");q->set_text("main\nrelease");q->set_width(60);leave(Kind::TextPresentation,std::move(r),Response::kTextPresentation);}
        {Request r;auto *q=r.mutable_text_presentation();q->set_tree_id(tree);q->set_mode("url");q->set_text("https://git.example.com/repo");leave(Kind::TextPresentation,std::move(r),Response::kTextPresentation);}
        QProcess rev;rev.setWorkingDirectory(root_);auto env=fixtureGitEnvironment();rev.setProcessEnvironment(env);
        rev.start(git_,{"rev-parse","HEAD:focus.txt"});QVERIFY(fixtureNativeSucceeded(rev));QCOMPARE(rev.exitCode(),0);
        const auto nativeBlob=rev.readAllStandardOutput().trimmed();QVERIFY(fixtureFullOid(nativeBlob,int(head.size())));const auto sampleBlob=nativeBlob.toStdString();
        {Request r;auto *q=r.mutable_archive_origin();q->set_tree_id(tree);q->set_blob_oid(sampleBlob);leave(Kind::ArchiveOrigin,std::move(r),Response::kArchiveOrigin);}
        {Request r;auto *q=r.mutable_index_object();q->set_tree_id(tree);q->set_mode("write_tree");leave(Kind::IndexObject,std::move(r),Response::kIndexObject);}
        {Request r;auto *q=r.mutable_private_export();q->set_tree_id(tree);q->set_mode("blob");q->set_blob_oid(sampleBlob);q->set_confirm_private(true);leave(Kind::PrivateExport,std::move(r),Response::kPrivateExport);}
        {Request r;r.mutable_tree_construct()->set_tree_id(tree);leave(Kind::TreeConstruct,std::move(r),Response::kTreeConstruct);}
        {Request r;auto *q=r.mutable_commit_construct();q->set_tree_id(tree);q->set_mode("tag");q->set_target_oid(head);q->set_tag_name("private-late");q->set_message("fixture");leave(Kind::CommitConstruct,std::move(r),Response::kCommitConstruct);}
        {Request r;auto *q=r.mutable_tree_index_diff();q->set_tree_id(tree);q->set_mode("index");q->set_left_tree("HEAD");leave(Kind::TreeIndexDiff,std::move(r),Response::kTreeIndexDiff);}
        {Request r;auto *q=r.mutable_object_pair_diff();q->set_tree_id(tree);auto *pair=q->add_pairs();pair->set_old_oid(sampleBlob);pair->set_new_oid(sampleBlob);pair->set_path_key("focus.txt");leave(Kind::ObjectPairDiff,std::move(r),Response::kObjectPairDiff);}
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void objectInspectorNavigatesTreeAndReturns(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *action=window.findChild<QPushButton*>("objectInspectButton");QVERIFY(action);const auto before=read(".git/index");
        int step=0;bool captured=false;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>25000)problem="object inspector watchdog: "+fixtureModalState(window,step);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,step);unwindFixtureModals();};
            if(d->findChild<QLineEdit*>("objectInspectOid")){if(!postModal(d,"accept"))fail("cannot queue object input");return;}
            auto *table=d->findChild<QTableWidget*>("objectInspectFields");if(!table||table->rowCount()==0||!table->item(0,0)){fail("object inspector actual fields absent");return;}
            auto click=[&](const QString &text){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==text&&b->isEnabled()){if(!postModal(b,"click"))fail("cannot queue object navigation");return;}fail("missing enabled object navigation");};
            if(step==0&&table->item(0,0)->text()=="tree"&&table->item(0,1)&&table->item(0,2)&&table->item(0,2)->text()=="tree"&&table->item(0,1)->text().size()==(window.repo_.object_format()=="sha256"?64:40)){table->setCurrentCell(0,0);captured=captureCommonFixture(d,"GD-095");if(!captured){fail("GD095 capture failed");return;}step++;click(QStringLiteral("进入所选对象"));return;}
            if(step==1&&table->item(0,0)->text()=="focus.txt"){step++;click(QStringLiteral("返回上一对象"));return;}
            if(step==2&&table->item(0,0)->text()=="tree"){step++;postModal(d,"reject");return;}
            fail("actual object navigation fields mismatch");
        });
        timer.start();QVERIFY(postModal(action,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(step==3&&!window.active_),qPrintable(fixtureModalState(window,step)),30000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(captured);
        QCOMPARE(read(".git/index"),before);
    }

    void indexConflictActualStagesAndCandidateNoWrite(){
        QVERIFY(git({"commit","-qam","clean fixture"}));QVERIFY(git({"branch","source"}));QVERIFY(write("focus.txt","target\n"));QVERIFY(git({"commit","-qam","target"}));QVERIFY(git({"switch","-q","source"}));QVERIFY(write("focus.txt","source\n"));QVERIFY(git({"commit","-qam","source"}));QVERIFY(git({"switch","-q","main"}));QVERIFY(!git({"merge","--no-ff","source"}));
        const auto before=read(".git/index"),working=read("focus.txt");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.pages_->setCurrentWidget(w.historyPage_);
        int stage=0;QString previousTitle;QElapsedTimer watchdog;watchdog.start();QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(previousTitle!=d->windowTitle()){previousTitle=d->windowTitle();qInfo()<<"index conflict fixture modal"<<stage<<previousTitle;}
            if(watchdog.elapsed()>45000){d->reject();return;}
            auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("索引文件")){if(auto *conflicts=d->findChild<QCheckBox*>("indexInspectConflicts"))conflicts->setChecked(true);++stage;click("展开索引项");return;}
            if(stage==1&&d->windowTitle()==QStringLiteral("索引文件结果")){auto *t=d->findChild<QTableWidget*>("indexInspectRows");if(t&&t->rowCount()==3){t->setCurrentCell(0,0);++stage;click("复核所选冲突路径");}return;}
            if(d->windowTitle()!=QStringLiteral("固定冲突索引复核"))return;
            auto *t=d->findChild<QTableWidget*>("indexConflictText");auto *draft=d->findChild<QTextEdit*>("indexConflictDraft");
            if(stage==2&&t&&draft&&t->rowCount()&&t->item(0,2)->text()=="target"&&t->item(0,3)->text()=="source"){draft->setPlainText("manual resolution\n");++stage;click("复核候选并计算对象标识");return;}
            if(stage==3&&draft&&draft->toPlainText()=="manual resolution\n"){for(auto *l:d->findChildren<QLabel*>())if(l->text().contains(QStringLiteral("当前冲突仍未解决"))){++stage;break;}d->reject();}
        });timer.start();auto *b=w.findChild<QPushButton*>("indexInspectButton");QVERIFY(b);b->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),working);
    }
    void indexInspectShowsMissingConflictStage(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto env=fixtureGitEnvironment();
        QProcess rev;rev.setProcessEnvironment(env);rev.setWorkingDirectory(root_);rev.start(git_,{"rev-parse","HEAD:focus.txt"});QVERIFY(fixtureNativeSucceeded(rev));const auto blob=rev.readAllStandardOutput().trimmed();
        QVERIFY(fixtureFullOid(blob,window.repo_.object_format()=="sha256"?64:40));QVERIFY(git({"update-index","--force-remove","--","focus.txt"}));
        QProcess update;update.setWorkingDirectory(root_);update.setProcessEnvironment(env);
        update.start(git_,{"update-index","--index-info"});QVERIFY(update.waitForStarted(15000));const auto indexInput="100644 "+blob+" 1\tfocus.txt\n100644 "+blob+" 3\tfocus.txt\n";QCOMPARE(update.write(indexInput),qint64(indexInput.size()));update.closeWriteChannel();QVERIFY(fixtureNativeSucceeded(update));QCOMPARE(update.exitCode(),0);
        const auto before=read(".git/index");auto *action=window.findChild<QPushButton*>("indexInspectButton");QVERIFY(action);
        bool shown=false,captured=false;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>25000)problem="index inventory watchdog: "+fixtureModalState(window,shown?2:0);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            if(auto *scope=d->findChild<QLineEdit*>("indexInspectScope")){
                scope->setText("focus.txt");auto *c=d->findChild<QCheckBox*>("indexInspectConflicts");auto *run=d->findChild<QPushButton*>("indexInspectRun");if(c&&run){c->setChecked(true);if(run->isEnabled()&&postModal(run,"click"))return;}problem="index inputs absent/disabled";unwindFixtureModals();return;
            }
            if(auto *table=d->findChild<QTableWidget*>("indexInspectRows")){
                shown=table->rowCount()==3&&table->columnCount()==4&&table->item(0,0)&&table->item(0,3)&&table->item(1,1)&&table->item(1,3)&&table->item(2,3)&&table->item(0,0)->text()=="focus.txt"&&table->item(0,3)->text()==QString::fromLatin1(blob)&&table->item(1,1)->text().startsWith("2 ")&&table->item(1,3)->text()==QStringLiteral("该阶段不存在")&&table->item(2,3)->text()==QString::fromLatin1(blob);
                if(shown)captured=captureCommonFixture(d,"GD-097");auto *close=d->findChild<QPushButton*>("indexInspectClose");if(!shown||!captured||!close||!postModal(close,"click")){problem="actual missing stage/capture/close proof failed";unwindFixtureModals();}return;
            }
            problem="unexpected index modal: "+fixtureModalState(window,0);unwindFixtureModals();
        });
        timer.start();QVERIFY(postModal(action,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(shown&&captured&&!window.active_),qPrintable(fixtureModalState(window,shown?2:0)),30000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(read(".git/index"),before);
    }

    void rawFileHashCopiesFullObjectId(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *action=window.findChild<QPushButton*>("fileHashButton");QVERIFY(action);
        const auto before=read(".git/index");QString id;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *path=d->findChild<QLineEdit*>("fileHashPath")){
                path->setText("focus.txt");auto *consent=d->findChild<QCheckBox*>("fileHashConsent");if(consent){consent->setChecked(true);d->accept();return;}
            }
            if(auto *field=d->findChild<QLineEdit*>("fileHashOid")){if(field->isReadOnly())id=field->text();d->accept();return;}
            d->reject();
        });
        timer.start();action->click();QTRY_VERIFY_WITH_TIMEOUT(!id.isEmpty()&&!window.active_,30000);timer.stop();
        QCOMPARE(QApplication::clipboard()->text(),id);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void selectedLiveFileHashActualConsentCopiesCompleteOid_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void selectedLiveFileHashActualConsentCopiesCompleteOid(){
#ifndef Q_OS_LINUX
        QSKIP("selected live measurement capability currently Linux only");
#else
        QFETCH(QString,format);
        QProcess hash;hash.setWorkingDirectory(root_);auto env=fixtureGitEnvironment();hash.setProcessEnvironment(env);hash.start(git_,{"hash-object","--no-filters","--","focus.txt"});QVERIFY(fixtureNativeSucceeded(hash));QCOMPARE(hash.exitCode(),0);const auto expected=QString::fromLatin1(hash.readAllStandardOutput().trimmed());QVERIFY(fixtureFullOid(expected.toLatin1(),format=="sha256"?64:40));
        const auto before=read(".git/index"),head=read(".git/refs/heads/main"),config=read(".git/config"),live=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *action=window.findChild<QPushButton*>("fileHashButton");QVERIFY(action);
        int phase=0;QString problem,id;bool gated=false,captured=false;QTimer timer;timer.setInterval(25);QElapsedTimer elapsed;elapsed.start();
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto fail=[&](const QString &why){problem=why+"; "+fixtureModalState(window,phase);unwindFixtureModals();};
            if(elapsed.elapsed()>25000){fail("live hash modal watchdog");return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(phase==0){if(auto *path=d->findChild<QLineEdit*>("fileHashPath")){path->setText("focus.txt");auto *b=d->findChild<QPushButton*>("selectedLiveHashPrepare");if(!b||!b->isEnabled()){fail("missing live selection preflight");return;}phase=1;if(!postModal(b,"click"))fail("cannot queue live preflight");return;}}
            if(phase==1){if(auto *consent=d->findChild<QCheckBox*>("selectedLiveHashConsent")){auto *b=d->findChild<QPushButton*>("selectedLiveHashRead");if(!b){fail("missing separately authorized read");return;}gated=!b->isEnabled();consent->setChecked(true);if(!gated||!b->isEnabled()){fail("live read consent gate failed");return;}phase=2;if(!postModal(b,"click"))fail("cannot queue explicitly authorized read");return;}}
            if(phase==2){if(auto *field=d->findChild<QLineEdit*>("selectedLiveHashOid")){id=field->text();if(!field->isReadOnly()||id!=expected||field->toolTip()!=expected||field->accessibleName().isEmpty()){fail("actual full OID mismatch or accessible value absent");return;}if(d->width()<580||field->contentsRect().width()<field->fontMetrics().horizontalAdvance(expected)+12){fail("actual complete OID field is too narrow");return;}captured=captureCommonFixture(d,"GD-096-live-"+format);if(!captured){fail("live digest evidence capture failed");return;}phase=3;if(!postModal(d,"accept"))fail("cannot queue complete identifier copy");return;}}
            // A queued action from the preceding phase may still be pending.
            if((phase==1&&d->findChild<QLineEdit*>("fileHashPath"))||(phase==2&&d->findChild<QCheckBox*>("selectedLiveHashConsent"))||(phase==3&&d->findChild<QLineEdit*>("selectedLiveHashOid")))return;
            fail("unexpected live hash dialog");
        });
        timer.start();QVERIFY(postModal(action,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!window.active_&&QApplication::clipboard()->text()==expected),qPrintable(fixtureModalState(window,phase)),30000);timer.stop();
        QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(gated&&captured);QCOMPARE(id,expected);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),live);
#endif
    }

    void refNameCheckReadOnlyValidAndInvalid(){
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        auto *action=window.findChild<QPushButton*>("refNameCheckButton");QVERIFY(action);
        const auto before=read(".git/index");int stage=0;QString candidate="feature/export-v2";bool valid=true;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *name=d->findChild<QLineEdit*>("refNameCandidate")){name->setText(candidate);d->accept();return;}
            if(auto *table=d->findChild<QTableWidget*>("refNameRules")){
                if(table->item(0,1)->text()==(valid?QStringLiteral("合法"):QStringLiteral("非法（不自动更名）")))stage++;
                d->accept();return;
            }d->reject();
        });
        timer.start();action->click();QTRY_COMPARE_WITH_TIMEOUT(stage,1,30000);QTRY_VERIFY(!window.active_);
        candidate="x..y";valid=false;action->click();QTRY_COMPARE_WITH_TIMEOUT(stage,2,30000);QTRY_VERIFY(!window.active_);
        QCOMPARE(read(".git/index"),before);
    }

    void defaultNoteDialogCopiesActualText(){
        QVERIFY(git({"notes","add","-m","note fixture","HEAD"}));const auto index=read(".git/index");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.detailOid_==QString::fromStdString(window.repo_.head_oid()),30000);
        bool shown=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *body=dialog->findChild<QTextEdit*>("commitNoteText");
            if(body&&body->isReadOnly()&&body->toPlainText()=="note fixture\n"){
                for(auto *b:dialog->findChildren<QPushButton*>())if(b->text()==QStringLiteral("复制注释")){shown=true;b->click();return;}
            }
            dialog->reject();
        });
        timer.start();window.commitNote_->click();QTRY_VERIFY_WITH_TIMEOUT(shown&&!window.active_,30000);
        QCOMPARE(QApplication::clipboard()->text(),QStringLiteral("note fixture\n"));QCOMPARE(read(".git/index"),index);
    }

    void selectedTagSignatureActualLightAnnotatedAndStale_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void selectedTagSignatureActualLightAnnotatedAndStale(){
        QFETCH(QString,format);const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"commit","-qm","second"}));const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(base!=tip);QVERIFY(git({"tag","light",base}));QVERIFY(git({"tag","-a","annotated",tip,"-m","unsigned annotation"}));
        const auto annotated=QString::fromUtf8(read(".git/refs/tags/annotated")).trimmed();QVERIFY(annotated!=tip);
        const auto before=read(".git/index"),head=read(".git/HEAD"),live=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==tip,30000);
        int phase=0,tagReplies=0;bool stale=false;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){
            if(r.has_tag_signature_review())++tagReplies;
            if(r.has_failure()&&phase==5&&r.failure().code()==gitdock::v1::STALE_CONTEXT)stale=true;
        });
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="tag signature watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(auto *action=d->findChild<QPushButton*>("tagSignatureReviewButton")){
                auto *rows=d->findChild<QTableWidget*>();if(!rows||(phase!=0&&phase!=2&&phase!=4)){fail("unexpected local tag picker");return;}
                const auto name=phase==2?QStringLiteral("annotated"):QStringLiteral("light");int row=-1;
                for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)&&rows->item(i,0)->text()==name){row=i;break;}
                if(row<0){fail("actual selected tag missing");return;}rows->setCurrentCell(row,0);rows->selectRow(row);
                if(!action->isEnabled()||rows->item(row,2)->text()!=(phase==2?annotated:base)){fail("actual selected ref and object mismatch");return;}
                if(phase==4&&!git({"tag","-f","light",tip})){fail("fixture actor failed to move selected ref");return;}
                ++phase;if(!postModal(action,"click"))fail("cannot queue exact selected tag review");return;
            }
            if(auto *status=d->findChild<QLabel*>("tagSignatureState")){
                auto *scope=d->findChild<QLabel*>("tagSignatureScope"),*target=d->findChild<QLabel*>("tagSignatureTarget");
                auto *open=d->findChild<QPushButton*>("tagSignatureTargetButton");
                if(!scope||!target||!open||!open->isEnabled()||!target->text().contains(QStringLiteral("没有执行目标提交签名验证"))){fail("actual target hash/navigation receipt absent");return;}
                if(phase==1){
                    if(!status->text().contains(QStringLiteral("没有独立可验证的标签对象"))||!scope->text().contains("refs/tags/light")||!scope->text().contains(base)||!target->text().contains(base)||d->findChild<QTableWidget*>("signaturePrerequisiteRows")||
                        !captureCommonFixture(d,"GD-081-lightweight-"+format)){fail("lightweight tag confused with target signature or lost actual target");return;}
                }else if(phase==3){
                    auto *items=d->findChild<QTableWidget*>("signaturePrerequisiteRows");auto *envelope=d->findChild<QLabel*>("signatureEnvelopeState");
                    if(!scope->text().contains("refs/tags/annotated")||!scope->text().contains(annotated)||!target->text().contains(tip)||!items||items->rowCount()!=5||!envelope||!envelope->text().contains(QStringLiteral("未发现"))){fail("annotated tag and target not separately observed");return;}
                }else{fail("stale selected tag opened a result");return;}
                ++phase;if(!postModal(open,"click"))fail("cannot navigate exact verified target detail");return;
            }
            fail("unexpected tag signature modal");
        });
        timer.start();deadline.start();QVERIFY(postModal(w.tagList_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_&&w.detailOid_==base),qPrintable(fixtureModalState(w,phase)),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(tagReplies,1);
        deadline.restart();QVERIFY(postModal(w.tagList_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==4&&!w.active_&&w.detailOid_==tip),qPrintable(fixtureModalState(w,phase)),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(tagReplies,2);
        deadline.restart();QVERIFY(postModal(w.tagList_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==5&&!w.active_&&stale),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(stale);QCOMPARE(tagReplies,2);QCOMPARE(w.detailOid_,tip);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),live);QCOMPARE(QString::fromUtf8(read(".git/refs/heads/main")).trimmed(),tip);
        QCOMPARE(QString::fromUtf8(read(".git/refs/tags/light")).trimmed(),tip);QCOMPARE(QString::fromUtf8(read(".git/refs/tags/annotated")).trimmed(),annotated);
    }

    void signaturePrerequisitesUnknownAreNotInvalid_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void signaturePrerequisitesUnknownAreNotInvalid(){
        QFETCH(QString,format);const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        // Actual stored synthetic armor is metadata, not a valid signature.
        // Fixture actor generates it with the selected real native Git.
        auto env=fixtureGitEnvironment();
        auto *native=new QProcess(this);native->setProcessEnvironment(env);native->setWorkingDirectory(root_);native->start(git_,{"rev-parse","HEAD^{tree}"});QVERIFY(fixtureNativeSucceeded(*native));
        const auto tree=native->readAllStandardOutput().trimmed();QVERIFY(fixtureFullOid(tree,format=="sha256"?64:40));
        const QByteArray raw="tree "+tree+"\nparent "+base.toUtf8()+"\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n synthetic fixture marker\n -----END SSH SIGNATURE-----\n\nmetadata fixture\n";
        native->start(git_,{"hash-object","-w","-t","commit","--stdin"});QVERIFY(native->waitForStarted(15000));QCOMPARE(native->write(raw),qint64(raw.size()));native->closeWriteChannel();QVERIFY(fixtureNativeSucceeded(*native));
        const auto signedOid=QString::fromUtf8(native->readAllStandardOutput().trimmed());native->deleteLater();QVERIFY(fixtureFullOid(signedOid.toLatin1(),format=="sha256"?64:40)&&signedOid!=base);
        QVERIFY(git({"update-ref","refs/heads/main",signedOid,base}));QVERIFY(git({"config","gpg.program","fixture-unavailable-verifier"}));QVERIFY(git({"config","user.signingkey","fixture-not-a-public-key"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),config=read(".git/config"),live=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,replies=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_signature_metadata())++replies;});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="signature prerequisite watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            auto *state=d->findChild<QLabel*>("signatureEnvelopeState");auto *rows=d->findChild<QTableWidget*>("signaturePrerequisiteRows");
            if(!state||!rows||rows->rowCount()!=5||rows->columnCount()!=2){fail("actual signature prerequisites absent");return;}
            if(phase==0){
                if(!state->text().contains(QStringLiteral("未发现可识别"))||!rows->item(1,1)->text().contains(QStringLiteral("无签名"))||!rows->item(4,1)->text().contains(QStringLiteral("不适用"))){fail("unsigned commit was treated as invalid or missing key");return;}
            }else if(phase==1){
                if(!state->text().contains("ssh")||!rows->item(1,1)->text().contains(QStringLiteral("不能判断是否缺少公钥"))||!rows->item(3,1)->text().contains(QStringLiteral("未执行"))||
                    !rows->item(3,1)->text().contains(QStringLiteral("没有程序错误"))||!rows->item(4,1)->text().contains(QStringLiteral("未验证"))||
                    !captureCommonFixture(d,"GD-080-unverified-"+format)){fail("unverified metadata invented key/verifier/validity conclusion");return;}
            }else{fail("unexpected signature metadata phase");return;}
            ++phase;if(!postModal(d,"reject"))fail("cannot close actual signature review");
        });
        timer.start();w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==base,30000);
        deadline.start();QVERIFY(postModal(w.signature_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==1&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==signedOid,30000);
        deadline.restart();QVERIFY(postModal(w.signature_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(replies,2);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),live);
    }

    void refAndSignatureMetadataRealDialogs(){
        QVERIFY(git({"tag","v-local"}));const auto before=read(".git/index");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        bool input=false,copied=false,checked=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *dialog=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                input=true;dialog->setTextValue("v-local\nrefs/heads/main");dialog->accept();return;
            }
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            for(auto *action:dialog->findChildren<QPushButton*>()){
                if(action->text()==QStringLiteral("按原顺序复制")){
                    const auto *list=dialog->findChild<QListWidget*>();
                    if(list&&list->count()==2&&list->item(0)->text().startsWith("v-local")&&list->item(1)->text().contains(head)){copied=true;action->click();return;}
                }
                if(dialog->windowTitle()==QStringLiteral("签名存在性（未验证）")&&action->text()==QStringLiteral("关闭")){
                    for(auto *l:dialog->findChildren<QLabel*>())if(l->text().contains(QStringLiteral("未发现可识别")))checked=true;
                    action->click();return;
                }
            }
            dialog->reject();
        });
        timer.start();window.exactRefs_->click();QTRY_VERIFY_WITH_TIMEOUT(input&&copied&&!window.active_,30000);
        QVERIFY(QApplication::clipboard()->text().startsWith("v-local"));
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.detailOid_==head,30000);
        window.signature_->click();QTRY_VERIFY_WITH_TIMEOUT(checked&&!window.active_,30000);timer.stop();
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void rangeContributorsAndVersionOptionsRealDialogs(){
        QVERIFY(git({"tag","v-fixture"}));MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto head=w.detailOid_;
        bool zero=false,longTag=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(d->windowTitle()==QStringLiteral("贡献者统计范围")){auto edit=d->findChildren<QLineEdit*>();if(edit.size()==2){edit[0]->setText(head);edit[1]->setText(head);d->accept();}}
            else if(d->windowTitle()==QStringLiteral("贡献者统计")){auto lists=d->findChildren<QListWidget*>();zero=lists.size()==2&&lists[0]->count()==0;d->reject();}
            else if(d->windowTitle()==QStringLiteral("版本描述条件"))d->accept();
            else if(d->windowTitle()==QStringLiteral("本地版本描述")){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("复制版本描述")){longTag=true;b->click();break;}}
        });timer.start();w.rangeContributors_->click();QTRY_VERIFY_WITH_TIMEOUT(zero&&!w.active_,30000);w.versionOptions_->click();QTRY_VERIFY_WITH_TIMEOUT(longTag&&!w.active_,30000);timer.stop();
        QVERIFY(QApplication::clipboard()->text().startsWith("v-fixture-0-g"));
    }
    void versionNoReachableTagRequiresExplicitAbbreviation_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void versionNoReachableTagRequiresExplicitAbbreviation(){
        QFETCH(QString,format);Q_UNUSED(format);
        const auto before=read(".git/index"),tip=read(".git/refs/heads/main"),head=read(".git/HEAD"),work=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto fixed=w.detailOid_;
        QApplication::clipboard()->setText("before-abbreviation-choice");
        int phase=0,replies=0;QString expected,problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_version_description()){++replies;expected=QString::fromStdString(r.version_description().abbreviation());}});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="version fallback watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](const QString &why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            auto *status=d->findChild<QLabel*>("versionDescriptionStatus");auto *choice=d->findChild<QCheckBox*>("versionAbbreviationChoice");auto *value=d->findChild<QLineEdit*>("versionObservedValue");auto *copy=d->findChild<QPushButton*>("versionObservedCopy");
            if(phase!=0||d->windowTitle()!=QStringLiteral("本地版本描述")||!status||!choice||!value||!copy||!status->text().contains(QStringLiteral("没有可达"))||!choice->isVisible()||choice->isChecked()||!value->isReadOnly()||!value->text().isEmpty()||copy->isEnabled()){
                fail("missing-tag observation must not select or copy a value");return;}
            const auto id=w.id_;choice->setChecked(true);const auto abbreviated=value->text();
            if(!copy->isEnabled()||abbreviated.size()<12||!fixed.startsWith(abbreviated)||abbreviated.contains('-')||w.id_!=id||w.active_){fail("actual abbreviation selection was not a pure display action");return;}
            choice->setChecked(false);
            if(copy->isEnabled()||!value->text().isEmpty()||QApplication::clipboard()->text()!="before-abbreviation-choice"||w.id_!=id){fail("revoked choice retained/copyed fallback");return;}
            choice->setChecked(true);if(value->text()!=abbreviated||!copy->isEnabled()||!captureCommonFixture(d,"GD-066-no-tag-"+format)){fail("exact selected fallback changed or capture failed");return;}
            phase=1;if(!postModal(copy,"click"))fail("cannot copy explicitly selected abbreviation");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.version_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==1&&!w.active_&&replies==1),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(expected.size()>=12&&fixed.startsWith(expected));QCOMPARE(QApplication::clipboard()->text(),expected);QCOMPARE(replies,1);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);
    }

    void historyInsightsOpenSampleCommitAndCopyExactTag() {
        QVERIFY(git({"tag","v-ui"}));
        const auto before=read(".git/index");const auto ref=read(".git/refs/heads/main");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        bool opened=false,copied=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            for(auto *action:dialog->findChildren<QPushButton*>()){
                if(action->text()==QStringLiteral("查看所选提交")){
                    const auto lists=dialog->findChildren<QListWidget*>();
                    if(lists.size()!=2||lists[0]->count()!=1||lists[1]->count()!=1||
                       !lists[0]->item(0)->text().contains("Fixture")||lists[1]->item(0)->text()!=head)break;
                    opened=true;captured=captureCommonFixture(dialog,"GD-065");action->click();return;
                }
                if(action->text()==QStringLiteral("复制版本描述")){copied=true;action->click();return;}
            }
            dialog->reject();
        });
        timer.start();QVERIFY(window.contributors_->isEnabled());window.contributors_->click();
        QTRY_VERIFY_WITH_TIMEOUT(opened&&!window.active_&&window.detailOid_==head,30000);
        QApplication::clipboard()->setText("before");
        QVERIFY(window.version_->isEnabled());window.version_->click();
        QTRY_VERIFY_WITH_TIMEOUT(copied&&!window.active_,30000);timer.stop();QVERIFY(captured);
        QCOMPARE(QApplication::clipboard()->text(),QString("v-ui"));QCOMPARE(read(".git/index"),before);
        QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void messageSearchOpensDetailWithoutChangingTopology() {
        const auto before=read(".git/index");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        const auto rows=window.model_.rowCount();QCOMPARE(rows,1);
        // Drive the actual dialog while the nested event loop is running.
        bool chosen=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());
            if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();
            auto *buttons=dialog->findChild<QDialogButtonBox*>();
            if(!table||!buttons||table->rowCount()!=1){dialog->reject();return;}
            table->selectRow(0);
            for(auto *button:buttons->buttons())if(buttons->buttonRole(button)==QDialogButtonBox::AcceptRole){
                chosen=button->isEnabled();if(chosen)button->click();else dialog->reject();return;
            }
            dialog->reject();
        });
        timer.start();window.search_->setText("base");window.messageSearch_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.detailOid_==head,30000);
        timer.stop();QVERIFY(chosen);
        QCOMPARE(window.model_.rowCount(),rows);QVERIFY(window.history_->selectionModel()->selectedRows().isEmpty());
        QCOMPARE(window.listedDetailOid_,head);QCOMPARE(read(".git/index"),before);
        QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
        // Choosing a real history row leaves the independent result mode.
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QVERIFY(window.listedDetailOid_.isEmpty());QCOMPARE(window.detailOid_,head);
    }

    void patchRangeButtonShowsEmptyAndNonemptyRanges(){
        QVERIFY(git({"branch","fixture-base"}));QVERIFY(git({"commit","-qm","second"}));
        const auto base=QString::fromUtf8(read(".git/refs/heads/fixture-base")).trimmed();
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.patchRangeButton_->isEnabled(),30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        bool captured=false;
        for(bool empty:{true,false}) {
            bool received=false;QString problem;int phase=0;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);
            connect(&timer,&QTimer::timeout,&window,[&]{
                if(problem.isEmpty()&&deadline.elapsed()>25000)problem="patch range watchdog: "+fixtureModalState(window,phase);
                if(!problem.isEmpty()){unwindFixtureModals();return;}
                if(phase==0){if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){auto start=empty?head:base;input->setTextValue(QStringList{start,head,start,head}.join('\n'));phase=1;if(!postModal(input,"accept"))problem="cannot queue actual patch range input";return;}}
                if(phase==1){if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());d&&d->windowTitle().contains("两轮补丁范围结果")){
                    auto *table=d->findChild<QTableWidget*>();received=table&&table->rowCount()==(empty?0:1);
                    if(received&&!empty)received=table->columnCount()>=4&&table->item(0,1)&&table->item(0,3)&&table->item(0,1)->text().contains(head)&&table->item(0,3)->text()=="=";
                    if(received&&!empty)captured=captureCommonFixture(d,"GD-069");if(!received||(!empty&&!captured))problem="patch range assertion/capture failed: "+fixtureModalState(window,phase);
                    phase=2;postModal(d,"reject");return;
                }}
            });
            timer.start();QVERIFY(postModal(window.patchRangeButton_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&received&&!window.active_),qPrintable(fixtureModalState(window,phase)),30000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        }
        QVERIFY(captured);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void patchDialogComparesFixedCommitsWithoutWriting() {
        const auto before=read(".git/index"); MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.patchButton_->isEnabled(),30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        for(bool compare:{false,true}) {
            bool received=false,correct=false;QTimer timer;timer.setInterval(10);
            connect(&timer,&QTimer::timeout,&window,[&]{
                if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                    input->setTextValue(compare?head:QString());input->accept();return;
                }
                if(auto *box=qobject_cast<QMessageBox*>(QApplication::activeModalWidget())){
                    received=true;correct=box->text().contains(head)&&box->text().contains("根提交")&&
                        (compare?box->text().startsWith("补丁等价"):!box->text().startsWith("补丁等价"));box->accept();
                }
            });
            timer.start();window.patchButton_->click();QTRY_VERIFY_WITH_TIMEOUT(received&&!window.active_,30000);QVERIFY(correct);
        }
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void amendDraftReviewsFrozenHeadAndNeverWrites(){
        const auto before=read(".git/index"),headBefore=read(".git/refs/heads/main"),live=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QVERIFY(window.amendDraft_->isEnabled());
        bool reviewed=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                input->setTextValue("replacement");input->accept();return;
            }
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(dialog->windowTitle()=="修订 HEAD 草稿复核（只读）"){
                for(auto *l:dialog->findChildren<QLabel*>())if(l->text().contains(QString::fromStdString(window.repo_.head_oid()))&&l->text().contains("可能影响共享历史"))reviewed=true;
            }
            dialog->reject();
        });
        timer.start();window.amendDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&reviewed,30000);timer.stop();
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),headBefore);QCOMPARE(read("focus.txt"),live);
    }

    void commitReviewShowsSensitiveHintAndNeverWrites() {
        QVERIFY(write(".env", "FIXTURE=true\n"));QVERIFY(write("notes.txt", "token=fixture-only\n"));QVERIFY(git({"add","--",".env","notes.txt"}));
        const auto before=read(".git/index");const auto headBefore=read(".git/refs/heads/main");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QVERIFY(window.commitReview_->isEnabled());
        bool entered=false,received=false,hinted=false,contentHinted=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                entered=true;input->setTextValue("fixture draft");input->accept();return;
            }
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *list=dialog->findChild<QListWidget*>();received=list!=nullptr;
            if(list)for(int i=0;i<list->count();++i){if(list->item(i)->text().contains(".env"))hinted=true;if(list->item(i)->text().contains("notes.txt"))contentHinted=true;}
            dialog->reject();
        });
        timer.start();window.commitReview_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&received,30000);timer.stop();
        QVERIFY(entered&&hinted&&contentHinted);QCOMPARE(window.commitMessageDraft_,QString("fixture draft"));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/refs/heads/main"),headBefore);
        QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));QCOMPARE(read(".env"),QByteArray("FIXTURE=true\n"));
    }

    void localTagsAndRemoteRefsOpenOnlyCommitTargets(){
        QVERIFY(git({"tag","fixture-tag"}));QVERIFY(git({"tag","tree-tag","HEAD^{tree}"}));
        QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));
        QVERIFY(git({"symbolic-ref","refs/remotes/origin/HEAD","refs/remotes/origin/main"}));
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());const auto rows=window.model_.rowCount();
        bool nonCommitDisabled=false,tagOpened=false,remoteOpened=false,tagCaptured=false,remoteCaptured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();auto *buttons=dialog->findChild<QDialogButtonBox*>();
            if(!table||!buttons||table->rowCount()!=2){dialog->reject();return;}
            QAbstractButton *open=nullptr;for(auto *b:buttons->buttons())if(buttons->buttonRole(b)==QDialogButtonBox::AcceptRole)open=b;
            if(!open){dialog->reject();return;}
            if(table->item(1,0)->text()=="tree-tag"){
                table->selectRow(1);nonCommitDisabled=!open->isEnabled();
                table->selectRow(0);tagOpened=open->isEnabled();if(nonCommitDisabled&&tagOpened&&table->item(0,0)->text()=="fixture-tag"&&table->item(0,2)->text()==head)tagCaptured=captureCommonFixture(dialog,"GD-039");
            }else if(table->item(0,0)->text()=="origin/HEAD"){
                table->selectRow(0);remoteOpened=open->isEnabled()&&table->item(0,3)->text()=="refs/remotes/origin/main";if(remoteOpened&&table->item(0,2)->text()==head)remoteCaptured=captureCommonFixture(dialog,"GD-051");
            }
            if(open->isEnabled())open->click();else dialog->reject();
        });
        timer.start();window.tagList_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&tagOpened&&window.detailOid_==head,30000);
        QVERIFY(nonCommitDisabled);QCOMPARE(window.model_.rowCount(),rows);
        window.remoteRefs_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&remoteOpened&&window.detailOid_==head,30000);
        timer.stop();QVERIFY(tagCaptured&&remoteCaptured);QCOMPARE(window.model_.rowCount(),rows);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void branchComparisonAndReflogOpenExactCommitDetails(){
        QVERIFY(git({"branch","side"}));const auto before=read(".git/index");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto head=QString::fromStdString(window.repo_.head_oid());
        bool chose=false,baseOpened=false,logOpened=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *buttons=dialog->findChild<QDialogButtonBox*>();if(!buttons){dialog->reject();return;}
            QAbstractButton *open=nullptr;for(auto *b:buttons->buttons())if(buttons->buttonRole(b)==QDialogButtonBox::AcceptRole)open=b;
            if(!open){dialog->reject();return;}
            if(auto *combo=dialog->findChild<QComboBox*>()){
                chose=combo->count()>=2;open->click();return;
            }
            if(auto *list=dialog->findChild<QListWidget*>()){
                if(list->count()==1){list->setCurrentRow(0);baseOpened=list->item(0)->text()==head&&open->isEnabled();if(baseOpened&&dialog->windowTitle()==QStringLiteral("分支历史对照"))captured=captureCommonFixture(dialog,"GD-067");}
            }else if(auto *table=dialog->findChild<QTableWidget*>()){
                if(table->rowCount()>=1){table->selectRow(0);logOpened=table->item(0,2)->text()==head&&open->isEnabled();}
            }
            if(open->isEnabled())open->click();else dialog->reject();
        });
        timer.start();window.branchCompare_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&baseOpened&&window.detailOid_==head,30000);QVERIFY(chose);
        window.reflog_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&logOpened&&window.detailOid_==head,30000);timer.stop();QVERIFY(captured);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void switchRiskDialogNeverSwitches(){
        QVERIFY(git({"commit","-qm","next"}));QVERIFY(git({"branch","fixture","HEAD~1"}));
        QVERIFY(write("focus.txt","staged\n"));QVERIFY(git({"add","focus.txt"}));
        QVERIFY(write("focus.txt","live\n"));
        const auto index=read(".git/index"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.switchRisk_->isEnabled());bool shown=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                input->setTextValue("refs/heads/fixture");input->accept();return;
            }
            if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){
                for(auto *l:d->findChildren<QLabel*>())if(l->text().contains("本地分支：fixture"))shown=true;
                d->reject();
            }
        });
        timer.start();window.switchRisk_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&shown,30000);timer.stop();
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);
        QCOMPARE(read("focus.txt"),QByteArray("live\n"));
    }
    void tagDraftDialogNeverCreatesTag(){
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.tagDraft_->isEnabled());int step=0;bool shown=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){
                if(step==0)input->setTextValue("release/fixture");
                if(step==2)input->setTextValue("release notes");
                ++step;input->accept();return;
            }
            if(auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget())){
                QString labels;for(auto *l:d->findChildren<QLabel*>()){labels+=l->text();if(l->text().contains("release/fixture"))shown=true;}
                if(shown&&d->windowTitle()==QStringLiteral("标签草稿 · 只读")&&labels.contains(QString::fromStdString(window.repo_.head_oid()))&&labels.contains(QStringLiteral("附注标签"))&&labels.contains(QStringLiteral("未创建")))captured=captureCommonFixture(d,"GD-040");
                d->reject();
            }
        });
        timer.start();window.tagDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&shown,30000);timer.stop();QVERIFY(captured);
        QCOMPARE(step,3);QVERIFY(!QFile::exists(QDir(root_).filePath(".git/refs/tags/release/fixture")));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }
    void resetRiskDialogIsReadOnly(){
        QVERIFY(git({"commit","-qm","next"}));
        QVERIFY(write("focus.txt","staged change\n"));QVERIFY(git({"add","focus.txt"}));
        QVERIFY(write("focus.txt","private live bytes\n"));
        const auto index=read(".git/index"),head=read(".git/refs/heads/main");
        MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.resetRisk_->isEnabled());bool path=false,unknown=false,onlyClose=false,modes=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *files=d->findChild<QListWidget*>())path=files->count()==1&&files->item(0)->text().contains("focus.txt")&&files->item(0)->text().contains("暂存重合");
            if(auto *b=d->findChild<QDialogButtonBox*>())onlyClose=b->standardButtons()==QDialogButtonBox::Close;
            for(auto *l:d->findChildren<QLabel*>())if(l->text().contains("忽略文件均未检查"))unknown=true;
            auto *soft=d->findChild<QRadioButton*>("resetSoftMode");auto *mixed=d->findChild<QRadioButton*>("resetMixedMode");auto *hard=d->findChild<QRadioButton*>("resetHardMode");auto *effects=d->findChild<QLabel*>("resetModeEffects");auto *write=d->findChild<QPushButton*>("resetRiskWriteBlocked");if(soft&&mixed&&hard&&effects&&write){soft->click();modes=effects->text().contains(QStringLiteral("索引：保留"));mixed->click();modes&=effects->text().contains(QStringLiteral("索引：拟替换"));hard->click();auto *footer=d->findChild<QDialogButtonBox*>();d->layout()->activate();modes&=effects->text().contains(QStringLiteral("备份"))&&!write->isEnabled()&&footer&&footer->isAncestorOf(write)&&write->isVisible()&&write->visibleRegion().boundingRect().height()>=write->height()-2&&effects->parentWidget()==d&&effects->isVisible()&&effects->visibleRegion().boundingRect().height()>=effects->height()-2&&effects->height()>=effects->heightForWidth(effects->width());if(modes)captured=captureCommonFixture(d,"GD-043");}
            d->reject();
        });
        timer.start();window.resetRisk_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&path,30000);timer.stop();QVERIFY(onlyClose);QVERIFY(unknown);QVERIFY(modes&&captured);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read("focus.txt"),QByteArray("private live bytes\n"));
    }
    void rebaseGroupingPreviewUpdatesExactTypedPlanAndNeverMovesRef(){
        QVERIFY(git({"commit","-qam","clean"}));QVERIFY(git({"switch","-qc","series"}));QVERIFY(write("one.txt","one\n",true));QVERIFY(git({"add","one.txt"}));QVERIFY(git({"commit","-qm","first change"}));
        QVERIFY(write("two.txt","two\n",true));QVERIFY(git({"add","two.txt"}));QVERIFY(git({"commit","-qm","second change"}));QVERIFY(git({"switch","main"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),series=read(".git/refs/heads/series"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int step=0;bool invalidBlocked=false,grouped=false,resetObserved=false,reworded=false,reviewed=false,captured=false;
        MaintenanceCaptureDriver driver;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=driver.next(w,step);if(!d)return;
            if(step==0&&d->windowTitle()==QStringLiteral("本地分支比较（只读）")){
                int selected=0;for(auto *c:d->findChildren<QComboBox*>()){
                    const auto side=c->accessibleName();if(side!=QStringLiteral("左侧分支")&&side!=QStringLiteral("右侧分支"))continue;
                    const auto name=side==QStringLiteral("左侧分支")?"refs/heads/main":"refs/heads/series";int row=-1;
                    for(int i=0;i<c->count();++i)if(c->itemText(i).contains(name)){row=i;break;}
                    if(row>=0){c->setCurrentIndex(row);++selected;}
                }
                if(selected!=2){driver.fail(w,step,"exact branch comparison selection missing");return;}
                ++step;driver.click(w,step,d,"开始比较");return;
            }
            if(step==1&&d->windowTitle()==QStringLiteral("分支历史对照")){++step;driver.click(w,step,d,"变基草稿（右到左）");return;}
            if(step==2&&d->findChild<QListWidget*>("rebaseSteps")){
                auto *list=d->findChild<QListWidget*>("rebaseSteps");auto *groups=d->findChild<QTableWidget*>("rebasePreviewGroups");auto *action=d->findChild<QComboBox*>("rebaseActionChoice");auto *apply=d->findChild<QPushButton*>("rebaseActionApply");auto *reset=d->findChild<QPushButton*>("rebaseReset");auto *start=d->findChild<QPushButton*>("rebaseExecuteBlocked");
                if(!list||!groups||!action||!apply||!reset||!start||list->count()!=2){driver.fail(w,step,"typed rebase controls missing");return;}
                // Squash/reset are synchronous in-dialog changes only. The
                // reword and review actions enter modals: always post them.
                list->setCurrentRow(0);action->setCurrentIndex(3);invalidBlocked=!apply->isEnabled()&&!start->isEnabled();
                list->setCurrentRow(1);action->setCurrentIndex(3);if(!apply->isEnabled()){driver.fail(w,step,"valid squash unavailable");return;}
                apply->click();grouped=groups->rowCount()==1&&groups->item(0,0)&&groups->item(0,0)->text().contains("second change");
                reset->click();resetObserved=groups->rowCount()==2;
                if(!invalidBlocked||!grouped||!resetObserved){driver.fail(w,step,"actual grouping/reset invariants failed");return;}
                list->setCurrentRow(1);action->setCurrentIndex(3);apply->click();list->setCurrentRow(0);action->setCurrentIndex(2);
                if(!apply->isEnabled()){driver.fail(w,step,"valid reword unavailable");return;}++step;driver.post(w,step,apply,"click");return;
            }
            if(step==3){if(auto *input=qobject_cast<QInputDialog*>(d)){if(input->inputMode()!=QInputDialog::TextInput){driver.fail(w,step,"unexpected reword input mode");return;}
                input->setTextValue("rewritten fixture group");++step;driver.post(w,step,input,"accept");return;}}
            if(step==4&&d->findChild<QTableWidget*>("rebasePreviewGroups")){
                auto *groups=d->findChild<QTableWidget*>("rebasePreviewGroups");reworded=groups->rowCount()==1&&groups->item(0,0)&&groups->item(0,0)->text().contains("rewritten fixture group")&&groups->item(0,0)->text().contains("second change");
                if(!reworded||!driver.capture(w,step,d,"GD-006")){if(driver.problem.isEmpty())driver.fail(w,step,"reworded group not verified");return;}captured=true;++step;driver.click(w,step,d,"复核草稿");return;
            }
            if(step==5){if(auto *m=qobject_cast<QMessageBox*>(d)){
                // macOS native sheets may have no window title. Match exact
                // semantic result and actual OK control, never title alone.
                const auto text=m->text();auto *ok=m->button(QMessageBox::Ok);
                reviewed=text.contains(QStringLiteral("保留 1 组，丢弃 0 项"))&&text.contains(QStringLiteral("未执行变基"))&&QRegularExpression("[0-9a-f]{64}").match(text).hasMatch();
                if(!reviewed||!ok||!ok->isEnabled()||m->icon()!=QMessageBox::Information){driver.fail(w,step,"native review result mismatch");return;}
                ++step;driver.post(w,step,ok,"click");return;
            }}
            driver.fail(w,step,"unexpected rebase grouping modal");
        });driver.begin();timer.start();QVERIFY(postModal(w.branchCompare_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!driver.problem.isEmpty()||(step==6&&!w.active_),qPrintable(fixtureModalState(w,step)),30000);timer.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));
        QVERIFY(invalidBlocked&&grouped&&resetObserved&&reworded&&reviewed&&captured);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/series"),series);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFile::exists(QDir(root_).filePath(".git/rebase-merge")));
    }

    void recoveryBranchDraftNeverCreatesRef(){
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.branchDraft_->isEnabled());bool entered=false,reviewed=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){entered=true;input->setTextValue("recovery/fixture");input->accept();return;}
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            for(auto *text:dialog->findChildren<QLabel*>())if(text->text().contains("recovery/fixture"))reviewed=true;
            dialog->reject();
        });
        timer.start();window.branchDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&reviewed,30000);timer.stop();QVERIFY(entered);
        QVERIFY(!QFile::exists(QDir(root_).filePath(".git/refs/heads/recovery/fixture")));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

#if defined(Q_OS_LINUX)
    void ordinaryBranchCreateOnlyRequiresSelectedProofAndNeverSwitchesOrPublishes(){
        const auto before=read(".git/index"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);QCOMPARE(w.detailOid_,QString::fromUtf8(ref).trimmed());
        int stage=0;bool fields=false,captured=false;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(deadline.elapsed()>45000){d->reject();return;}
            if(stage==0){if(auto *input=qobject_cast<QInputDialog*>(d)){++stage;input->setTextValue("topic");input->accept();return;}}
            if(stage==1){auto *create=d->findChild<QPushButton*>("ordinaryBranchCreateOnly");if(create&&create->isEnabled()){++stage;create->click();return;}}
            if(stage==2){auto *plan=d->findChild<QPushButton*>("ordinaryBranchPrepare");auto *backup=d->findChild<QLineEdit*>("ordinaryBranchBackupPath"),*vault=d->findChild<QLineEdit*>("ordinaryBranchVaultPath"),*manifest=d->findChild<QLineEdit*>("ordinaryBranchManifestDigest"),*sha=d->findChild<QLineEdit*>("ordinaryBranchArchiveDigest");auto *switchBox=d->findChild<QCheckBox*>("ordinaryBranchSwitchBlocked"),*publish=d->findChild<QCheckBox*>("ordinaryBranchPublishBlocked");
                if(plan&&backup&&vault&&manifest&&sha&&switchBox&&publish){fields=!plan->isEnabled()&&backup->isReadOnly()&&vault->isReadOnly()&&backup->text().isEmpty()&&vault->text().isEmpty()&&!switchBox->isEnabled()&&!switchBox->isChecked()&&!publish->isEnabled()&&!publish->isChecked();manifest->setText(QString(64,'a'));sha->setText(QString(64,'b'));fields&=!plan->isEnabled();manifest->clear();sha->clear();captured=captureCommonFixture(d,"GD-036-ordinary-create-only");++stage;d->reject();return;}}
        });timer.start();w.branchDraft_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!w.active_,60000);timer.stop();QVERIFY(fields&&captured);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/topic")));
    }
#endif

#if defined(Q_OS_LINUX)
    void ordinarySelectedRenameKeepsExactNoncurrentBranchAndRequiresBackup(){
        QVERIFY(git({"-c","core.logAllRefUpdates=false","branch","old"}));const auto before=read(".git/index"),head=read(".git/HEAD"),main=read(".git/refs/heads/main"),old=read(".git/refs/heads/old"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(old,main);auto *rename=w.findChild<QPushButton*>("ordinaryRenameSelected");QVERIFY(rename);QVERIFY(!rename->isEnabled());auto rows=w.branches_->findItems("old",Qt::MatchExactly);QCOMPARE(rows.size(),1);w.branches_->setCurrentItem(rows.first());QTRY_VERIFY_WITH_TIMEOUT(rename->isEnabled()&&!w.active_,30000);
        bool verified=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto *name=d->findChild<QLineEdit*>("ordinaryRenameNewName"),*seed=d->findChild<QLineEdit*>("ordinaryRenameSeed"),*dest=d->findChild<QLineEdit*>("ordinaryRenameDestination");auto *go=d->findChild<QPushButton*>("ordinaryRenameBackup");if(!name||!seed||!dest||!go){d->reject();return;}bool oldShown=false;for(auto *text:d->findChildren<QLabel*>())oldShown|=text->text().contains("refs/heads/old");name->setText("new");verified=oldShown&&seed->isReadOnly()&&dest->isReadOnly()&&seed->text().isEmpty()&&dest->text().isEmpty()&&!go->isEnabled();captured=captureCommonFixture(d,"GD-035-ordinary-rename");d->reject();});timer.start();rename->click();timer.stop();QVERIFY(verified&&captured);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),main);QCOMPARE(read(".git/refs/heads/old"),old);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/new")));
    }
#endif

#if defined(Q_OS_LINUX)
    void ordinaryMergedDeleteFormOnlyLocalDefaultCancelAndProofRequired(){
        QVERIFY(git({"-c","core.logAllRefUpdates=false","branch","old"}));const auto before=read(".git/index"),head=read(".git/HEAD"),main=read(".git/refs/heads/main"),old=read(".git/refs/heads/old"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);auto *del=w.findChild<QPushButton*>("ordinaryDeleteSelected");QVERIFY(del);QVERIFY(!del->isEnabled());auto rows=w.branches_->findItems("old",Qt::MatchExactly);QCOMPARE(rows.size(),1);w.branches_->setCurrentItem(rows.first());QTRY_VERIFY_WITH_TIMEOUT(del->isEnabled()&&!w.active_,30000);
        bool verified=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto *local=d->findChild<QCheckBox*>("ordinaryDeleteLocalOnly"),*remote=d->findChild<QCheckBox*>("ordinaryDeleteRemoteBlocked"),*force=d->findChild<QCheckBox*>("ordinaryDeleteForceBlocked");auto *go=d->findChild<QPushButton*>("ordinaryDeleteBackup");auto *b=d->findChild<QDialogButtonBox*>();bool oldShown=false;for(auto *text:d->findChildren<QLabel*>())oldShown|=text->text().contains("refs/heads/old");verified=local&&remote&&force&&go&&b&&oldShown&&local->isChecked()&&!local->isEnabled()&&!remote->isChecked()&&!remote->isEnabled()&&!force->isChecked()&&!force->isEnabled()&&!go->isEnabled()&&b->button(QDialogButtonBox::Cancel)->isDefault();captured=captureCommonFixture(d,"GD-216-ordinary-local-delete");d->reject();});timer.start();del->click();timer.stop();QVERIFY(verified&&captured);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),main);QCOMPARE(read(".git/refs/heads/old"),old);QCOMPARE(read("focus.txt"),work);
    }
#endif

#if defined(Q_OS_LINUX)
    void ordinaryDetachedPreserveFormFixedTipAndNoDirectLeave(){
        QVERIFY(git({"-c","core.logAllRefUpdates=false","update-ref","--no-deref","HEAD",QString::fromUtf8(read(".git/refs/heads/main")).trimmed()}));QVERIFY(git({"-c","core.logAllRefUpdates=false","commit","-qm","detached"}));const auto before=read(".git/index"),head=read(".git/HEAD"),main=read(".git/refs/heads/main"),work=read("focus.txt");QVERIFY(head!=main);
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);auto *preserve=w.findChild<QPushButton*>("ordinaryDetachedPreserve");QVERIFY(preserve&&preserve->isEnabled());
        bool verified=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto *leave=d->findChild<QCheckBox*>("ordinaryDetachedLeaveBlocked"),*remote=d->findChild<QCheckBox*>("ordinaryDetachedRemoteBlocked");auto *name=d->findChild<QLineEdit*>("ordinaryDetachedName"),*seed=d->findChild<QLineEdit*>("ordinaryDetachedSeed"),*dest=d->findChild<QLineEdit*>("ordinaryDetachedDestination");auto *go=d->findChild<QPushButton*>("ordinaryDetachedBackup");bool tip=false;for(auto *text:d->findChildren<QLabel*>())tip|=text->text().contains(QString::fromUtf8(head).trimmed());if(name)name->setText("preserve");verified=tip&&leave&&remote&&name&&seed&&dest&&go&&!leave->isEnabled()&&!remote->isEnabled()&&seed->isReadOnly()&&dest->isReadOnly()&&seed->text().isEmpty()&&dest->text().isEmpty()&&!go->isEnabled();captured=captureCommonFixture(d,"GD-215-ordinary-detached-preserve");d->reject();});timer.start();preserve->click();timer.stop();QVERIFY(verified&&captured);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),main);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/preserve")));
    }
#endif

#if defined(Q_OS_LINUX)
    void ordinarySameTipSwitchFormNoStashCheckoutAndProofRequired(){
        QVERIFY(git({"-c","core.logAllRefUpdates=false","branch","other"}));const auto before=read(".git/index"),head=read(".git/HEAD"),main=read(".git/refs/heads/main"),other=read(".git/refs/heads/other"),work=read("focus.txt");QCOMPARE(main,other);MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);auto *sw=w.findChild<QPushButton*>("ordinarySameTipSwitchSelected");QVERIFY(sw);QVERIFY(!sw->isEnabled());auto rows=w.branches_->findItems("other",Qt::MatchExactly);QCOMPARE(rows.size(),1);w.branches_->setCurrentItem(rows.first());QTRY_VERIFY_WITH_TIMEOUT(sw->isEnabled()&&!w.active_,30000);
        bool verified=false,captured=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto *stash=d->findChild<QCheckBox*>("ordinarySameTipStashBlocked"),*checkout=d->findChild<QCheckBox*>("ordinarySameTipCheckoutBlocked");auto *seed=d->findChild<QLineEdit*>("ordinarySameTipSeed"),*dest=d->findChild<QLineEdit*>("ordinarySameTipDestination");auto *go=d->findChild<QPushButton*>("ordinarySameTipSwitchBackup");bool target=false;for(auto *text:d->findChildren<QLabel*>())target|=text->text().contains("refs/heads/other");verified=target&&stash&&checkout&&seed&&dest&&go&&!stash->isEnabled()&&!stash->isChecked()&&!checkout->isEnabled()&&!checkout->isChecked()&&seed->isReadOnly()&&dest->isReadOnly()&&!go->isEnabled();captured=captureCommonFixture(d,"GD-037-ordinary-same-tip-switch");d->reject();});timer.start();sw->click();timer.stop();QVERIFY(verified&&captured);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),main);QCOMPARE(read(".git/refs/heads/other"),other);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/stash")));
    }
#endif

    void reflogRecoveryBindsOlderRecordAndChecksCollisionWithoutWriting(){
        const auto old=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(!old.isEmpty());
        QVERIFY(git({"commit","-qm","next"}));QVERIFY(git({"branch","taken",old}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),work=read("focus.txt"),taken=read(".git/refs/heads/taken");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);QVERIFY(window.detailOid_!=old);
        int pass=0;QString requested="recovery/old-record";bool bound=false,available=false,collision=false,captured=false;
        QTimer timer;timer.setInterval(15);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(auto *timeline=dialog->findChild<QTableWidget*>("reflogTimeline")){
                auto *name=dialog->findChild<QLineEdit*>("reflogRecoveryName");auto *target=dialog->findChild<QLabel*>("reflogRecoveryTarget");auto *go=dialog->findChild<QPushButton*>("reflogRecoveryCheck");
                if(!name||!target||!go){dialog->reject();return;}
                for(int i=0;i<timeline->rowCount();++i)if(timeline->item(i,2)->text()==old){timeline->selectRow(i);bound=target->text().contains(old)&&target->height()>=target->fontMetrics().lineSpacing()*3;name->setText(requested);if(pass==0&&bound)captured=captureCommonFixture(dialog,"GD-007");go->click();return;}
                dialog->reject();return;
            }
            if(dialog->windowTitle()==QStringLiteral("分支草稿复核结果")){
                QString report;for(auto *l:dialog->findChildren<QLabel*>())report+=l->text();
                if(pass==0)available=report.contains(requested)&&report.contains(old)&&report.contains(QStringLiteral("未发现"));
                else collision=report.contains(requested)&&report.contains(old)&&report.contains(QStringLiteral("已有同名"));
                ++pass;dialog->reject();
            }else dialog->reject();
        });
        timer.start();window.reflog_->click();QTRY_VERIFY_WITH_TIMEOUT(pass==1&&!window.active_,30000);QVERIFY(bound&&available);
        requested="taken";window.reflog_->click();QTRY_VERIFY_WITH_TIMEOUT(pass==2&&!window.active_,30000);timer.stop();QVERIFY(bound&&collision&&captured);
        QVERIFY(!QFile::exists(QDir(root_).filePath(".git/refs/heads/recovery/old-record")));QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/taken"),taken);QCOMPARE(read("focus.txt"),work);
    }

    void reflogSelectedHistoricalComparisonCopiesExactOidAndDiscardsHiddenSelection(){
        const auto old=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(!old.isEmpty());
        QVERIFY(git({"commit","-qm","next"}));const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(tip!=old);
        const auto before=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt"),log=read(".git/logs/HEAD"),config=read(".git/config");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        gitdock::v1::BranchComparison observed;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_branch_comparison())observed=r.branch_comparison();});
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        const auto requests=w.id_;int phase=0;unsigned selectedLogRow=0;bool identity=false,comparison=false;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString &why){guard.fail(w,phase,why);};
            if(phase==0){
                auto *timeline=d->findChild<QTableWidget*>("reflogTimeline");auto *search=d->findChild<QLineEdit*>("reflogSearch");
                auto *name=d->findChild<QLineEdit*>("reflogRecoveryName");auto *target=d->findChild<QLabel*>("reflogRecoveryTarget"),*base=d->findChild<QLabel*>("reflogComparisonHead");
                auto *copy=d->findChild<QPushButton*>("reflogRecoveryCopyOid"),*compare=d->findChild<QPushButton*>("reflogRecoveryCompare"),*check=d->findChild<QPushButton*>("reflogRecoveryCheck");
                auto *branch=d->findChild<QRadioButton*>("reflogRecoveryBranchMode"),*pick=d->findChild<QRadioButton*>("reflogRecoveryPickBlocked"),*reset=d->findChild<QRadioButton*>("reflogRecoveryResetBlocked");
                if(!timeline||!search||!name||!target||!base||!copy||!compare||!check||!branch||!pick||!reset||!branch->isChecked()||pick->isEnabled()||reset->isEnabled()||copy->isEnabled()||compare->isEnabled()||check->isEnabled()||!base->text().contains(tip)){fail("actual GD007 initial scope/modes/disabled actions");return;}
                int selected=-1;for(int i=0;i<timeline->rowCount();++i)if(timeline->item(i,2)&&timeline->item(i,2)->text()==old){selected=i;break;}
                if(selected<0){fail("actual old reflog record missing");return;}selectedLogRow=static_cast<unsigned>(selected+1);
                timeline->selectRow(selected);name->setText("recovery/exact-old");
                if(!copy->isEnabled()||!compare->isEnabled()||!check->isEnabled()||target->accessibleDescription()!=old){fail("old record is not bound to all read-only actions");return;}
                copy->click();if(QApplication::clipboard()->text()!=old||w.id_!=requests+1){fail("exact copy issued an unexpected request or changed object");return;}
                search->setText("no-such-fixture-reflog-record");if(!timeline->isRowHidden(selected)||copy->isEnabled()||compare->isEnabled()||check->isEnabled()||!name->text().isEmpty()||!target->accessibleDescription().isEmpty()){fail("hidden stale selection retained an action or draft");return;}
                search->clear();timeline->selectRow(selected);name->setText("recovery/exact-old");
                identity=copy->isEnabled()&&compare->isEnabled()&&check->isEnabled()&&target->accessibleDescription()==old&&target->text().contains(old);
                if(!identity){fail("actual reselected historical identity mismatch");return;}
                if(!guard.capture(w,phase,d,"GD-007-selected-compare"))return;
                phase=1;guard.post(w,phase,compare,"click");return;
            }
            if(phase==1&&d->windowTitle()==QStringLiteral("分支历史对照")){
                QString report;for(auto *label:d->findChildren<QLabel*>())report+=label->text();
                auto *merge=d->findChild<QPushButton*>("branchComparisonMergePreview");auto *rebase=d->findChild<QPushButton*>("branchComparisonRebaseDraft");
                comparison=merge&&!merge->isEnabled()&&rebase&&!rebase->isEnabled()&&observed.head_reflog_row()==selectedLogRow&&report.contains(QStringLiteral("只读历史对照"))&&observed.tree_id()==w.repo_.tree_id()&&QString::fromStdString(observed.left_oid())==tip&&QString::fromStdString(observed.right_oid())==old&&observed.left_only()==1&&observed.right_only()==0&&observed.merge_bases_size()==1&&QString::fromStdString(observed.merge_bases(0))==old&&report.contains(tip)&&report.contains(old);
                if(!comparison){fail("actual typed historical comparison topology or displayed object mismatch");return;}
                if(!guard.capture(w,phase,d,"GD-007-selected-compare-result"))return;
                phase=2;guard.post(w,phase,d,"reject");return;
            }
            fail("unexpected historical comparison dialog");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.reflog_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(identity&&comparison);QCOMPARE(w.id_,requests+2);
        QVERIFY(guard.captures==QSet<QString>({"GD-007-selected-compare","GD-007-selected-compare-result"}));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),work);QCOMPARE(QString::fromUtf8(read(".git/refs/heads/main")).trimmed(),tip);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/recovery/exact-old")));
    }

    void immutableContentSearchOpensExactSourceLine(){
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.contentSearch_->isEnabled());bool entered=false,hit=false,context=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){entered=true;input->setTextValue("head");input->accept();return;}
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();auto *buttons=dialog->findChild<QDialogButtonBox*>();
            if(!table||!buttons){dialog->reject();return;}
            if(table->columnCount()==3&&table->rowCount()==1){
                hit=table->item(0,0)->text()=="focus.txt"&&table->item(0,1)->text()=="1"&&table->item(0,2)->text()=="head";
                table->selectRow(0);for(auto *button:buttons->buttons())if(buttons->buttonRole(button)==QDialogButtonBox::AcceptRole){button->click();return;}
            }else if(table->columnCount()==2&&table->rowCount()==2){context=table->item(0,0)->text()=="1"&&table->item(0,1)->text()=="head"&&table->item(1,1)->text()=="keep";}
            dialog->reject();
        });
        timer.start();window.contentSearch_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&context,30000);timer.stop();QVERIFY(entered&&hit);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("worktree\n"));
    }

    void largeFilesOpenObjectMetadata(){
        QVERIFY(write("large.bin",QByteArray(4096,'a')));QVERIFY(git({"add","--","large.bin"}));QVERIFY(git({"commit","-qm","large fixture"}));
        QVERIFY(write("large.bin","dirty"));const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        int stage=0;bool size=false,meta=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dlg=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dlg)return;
            auto *table=dlg->findChild<QTableWidget*>();auto *buttons=dlg->findChild<QDialogButtonBox*>();if(!buttons){dlg->reject();return;}
            if(stage==0&&table&&table->rowCount()==2&&table->columnCount()==3){
                size=table->item(0,0)->text()=="large.bin"&&table->item(0,1)->text()=="4096";table->selectRow(0);++stage;
                for(auto *b:buttons->buttons())if(b->text()=="查看对象元数据"&&b->isEnabled()){b->click();return;}
            }else if(stage==1){
                for(auto *l:dlg->findChildren<QLabel*>())if(l->text().contains("blob")&&l->text().contains("4096"))meta=true;
                ++stage;
            }
            dlg->reject();
        });
        timer.start();window.largeFiles_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&stage==2,30000);timer.stop();QVERIFY(size&&meta);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("large.bin"),QByteArray("dirty"));
    }

    void committedAttributesOpenObjectMetadata(){
        QVERIFY(write(".gitattributes","*.txt diff=fixture\n"));QVERIFY(git({"add","--",".gitattributes"}));
        QVERIFY(git({"commit","-qm","attributes fixture"}));QVERIFY(write(".gitattributes","*.txt diff=live\n"));
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        int stage=0;bool fixed=false,metadata=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dlg=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dlg)return;
            auto *table=dlg->findChild<QTableWidget*>();auto *buttons=dlg->findChild<QDialogButtonBox*>();if(!buttons){dlg->reject();return;}
            auto click=[&](const QString &name){for(auto *b:buttons->buttons())if(b->text()==name&&b->isEnabled()){b->click();return true;}return false;};
            if(stage==0&&table&&table->columnCount()==3){
                for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="focus.txt"){table->selectRow(i);++stage;click("提交文件属性");return;}
            }else if(stage==1&&table&&table->columnCount()==2){
                for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="diff"&&table->item(i,1)->text()=="fixture")fixed=true;
                ++stage;click("查看对象元数据");return;
            }else if(stage==2){
                for(auto *l:dlg->findChildren<QLabel*>())if(l->text().contains("blob")&&l->text().contains("字节"))metadata=true;
                ++stage;
            }
            dlg->reject();
        });
        timer.start();window.commitTree_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&stage==3,30000);timer.stop();QVERIFY(fixed&&metadata);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".gitattributes"),QByteArray("*.txt diff=live\n"));
    }

    void fixedTreeQueryFiltersAndCopiesExactPathWithoutChangingSource(){
        QVERIFY(QDir(root_).mkdir("folder space"));QVERIFY(write("folder space/actual.txt","committed text\n"));QVERIFY(git({"add","folder space"}));QVERIFY(git({"commit","-qm","tree query fixture"}));QVERIFY(write("folder space/actual.txt","dirty content\n"));
        const auto before=read(".git/index"),head=read(".git/HEAD"),work=read("folder space/actual.txt");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto oid=w.detailOid_;bool bound=false,filtered=false,copied=false,raw=false,captured=false,opened=false;int stage=0;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage<2){auto *table=d->findChild<QTableWidget*>("commitTreeResults");auto *filter=d->findChild<QLineEdit*>("commitTreePageFilter");auto *version=d->findChild<QLabel*>("commitTreeVersion");auto *dir=d->findChild<QLabel*>("commitTreeDirectory");auto *showRaw=d->findChild<QCheckBox*>("commitTreeRaw");if(!table||!filter||!version||!dir||!showRaw){d->reject();return;}
                if(stage==0){for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="folder space"){table->selectRow(i);++stage;click("打开选中项");return;}d->reject();return;}
                bound=version->text()==oid&&dir->text().contains("folder space")&&table->rowCount()==1&&table->item(0,0)->text()=="folder space/actual.txt";table->selectRow(0);filter->setText("not present");filtered=table->isRowHidden(0)&&table->selectedItems().isEmpty();filter->clear();table->selectRow(0);click("复制路径");copied=QApplication::clipboard()->text()=="folder space/actual.txt";showRaw->setChecked(true);raw=table->item(0,2)->text().contains("100644")&&table->item(0,2)->text().size()>40&&table->columnWidth(2)>table->fontMetrics().horizontalAdvance(table->item(0,2)->text());if(bound&&filtered&&copied&&raw)captured=captureCommonFixture(d,"GD-009");++stage;click("打开选中项");return;
            }
            if(stage==2){auto *table=d->findChild<QTableWidget*>();opened=table&&table->columnCount()==2&&table->rowCount()==1&&table->item(0,1)->text()=="committed text";++stage;d->reject();}
        });timer.start();w.commitTree_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!w.active_,30000);timer.stop();QVERIFY(bound&&filtered&&copied&&raw&&captured&&opened);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("folder space/actual.txt"),work);
    }

    void fixedTreeMissingBlobShowsExplicitStateAndOnlyFetchReview_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void fixedTreeMissingBlobShowsExplicitStateAndOnlyFetchReview(){
        QFETCH(QString,format);const QByteArray payload("unique disposable missing object fixture\n");
        QVERIFY(write("missing.txt",payload,true));QVERIFY(git({"add","--","missing.txt"}));QVERIFY(git({"commit","-qm","missing blob fixture"}));
        QVERIFY(git({"remote","add","origin","../unselected-missing-remote"}));
        QByteArray raw="blob "+QByteArray::number(payload.size());raw.append('\0');raw.append(payload);
        const auto blob=QString::fromLatin1(QCryptographicHash::hash(raw,format=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex());
        const auto loose=QDir(root_).filePath(".git/objects/"+blob.left(2)+"/"+blob.mid(2)),retained=temp_.filePath("retained-blob-"+QString::number(fixture_));
        QVERIFY(QFileInfo(loose).isFile());QVERIFY(!QFileInfo::exists(retained));
        auto bytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        const auto objectBytes=bytes(loose),before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),work=read("missing.txt"),config=read(".git/config"),log=read(".git/logs/HEAD");QVERIFY(!objectBytes.isEmpty());
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto fixed=w.detailOid_;
        gitdock::v1::CommitLineScope observed;int contentReplies=0,remoteReplies=0,liveReplies=0,phase=0;bool absent=false,route=false;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){
            if(r.has_commit_line_scope())observed=r.commit_line_scope();if(r.has_commit_file_context())++contentReplies;if(r.has_remote_config())++remoteReplies;
            if(r.has_live_remote_plan()||r.has_live_remote_observation()||r.has_live_fetch_observation())++liveReplies;
        });
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        const auto requests=w.id_;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString &why){guard.fail(w,phase,why);};
            if(phase==0){
                auto *table=d->findChild<QTableWidget*>("commitTreeResults");auto *open=d->findChild<QPushButton*>("commitTreeOpenSelected");if(!table||!open){fail("actual fixed tree open controls missing");return;}
                int row=-1;for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="missing.txt"&&table->item(i,2)->toolTip()==blob){row=i;break;}
                if(row<0){fail("actual selected blob identity not in tree");return;}
                // The separate disposable fixture actor removes only its
                // own exact loose object AFTER the tree was actually read.
                if(!QFile::rename(loose,retained)||QFileInfo::exists(loose)||bytes(retained)!=objectBytes||git({"cat-file","-e",blob})){fail("fixture blob absence not established");return;}
                table->selectRow(row);if(!open->isEnabled()){fail("selected historical file unavailable for review");return;}
                phase=1;guard.post(w,phase,open,"click");return;
            }
            if(phase==1&&d->objectName()=="commitTreeUnavailableObject"){
                auto *state=d->findChild<QLabel*>("commitLineScopeState"),*detail=d->findChild<QLabel*>("commitLineScopeDetail");
                auto *go=d->findChild<QPushButton*>("componentBlameRun"),*fetch=d->findChild<QPushButton*>("commitMissingObjectFetchReview");
                absent=observed.has_query()&&observed.query().oid()==fixed.toStdString()&&observed.query().path_key()=="missing.txt"&&observed.query().expected_blob_oid()==blob.toStdString()&&observed.blob_oid()==blob.toStdString()&&observed.status()=="missing_object"&&!observed.bytes_verified()&&!observed.byte_size()&&!observed.total_lines()&&state&&state->text().contains(QStringLiteral("尚不可读取"))&&state->text().contains(QStringLiteral("不会下载或将其当作空文件"))&&detail&&detail->text().contains(blob)&&detail->text().contains(fixed)&&detail->text().contains(QStringLiteral("未核验正文"))&&go&&!go->isEnabled()&&fetch&&fetch->isVisible()&&fetch->isEnabled()&&contentReplies==0&&remoteReplies==0;
                if(!absent){fail("actual missing object was not explicitly distinguished from empty content");return;}
                if(!guard.capture(w,phase,d,"GD-009-missing-object"))return;phase=2;guard.post(w,phase,fetch,"click");return;
            }
            if(phase==2&&d->windowTitle()==QStringLiteral("本地远端配置（脱敏）")){
                auto *table=d->findChild<QTableWidget*>();QString report;for(auto *l:d->findChildren<QLabel*>())report+=l->text();
                route=remoteReplies==1&&liveReplies==0&&contentReplies==0&&w.remoteReviewTab_==1&&table&&table->rowCount()==1&&table->item(0,0)->text()=="origin"&&report.contains(QStringLiteral("抓取前安全复核"))&&report.contains(QStringLiteral("不连接服务器"));
                if(!route){fail("missing-object route did not enter only selected offline fetch review");return;}
                phase=3;guard.post(w,phase,d,"reject");return;
            }
            fail("unexpected missing object modal");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.commitTree_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(absent&&route);QCOMPARE(w.id_,requests+3);QVERIFY(!QFileInfo::exists(loose));QCOMPARE(bytes(retained),objectBytes);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/config"),config);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read("missing.txt"),work);
    }

    void fixedTreeActualLateSelectedBlobScopeCannotReplaceNewCommit(){
        const auto older=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(write("next.txt","actual new committed content\n",true));QVERIFY(git({"add","--","next.txt"}));QVERIFY(git({"commit","-qm","newer tree selection"}));
        const auto tip=read(".git/refs/heads/main"),head=read(".git/HEAD"),before=read(".git/index"),work=read("next.txt"),log=read(".git/logs/HEAD");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto fixed=w.detailOid_;QVERIFY(fixed!=older);
        QVERIFY(w.model_.rowCount()>=2);QVERIFY(w.model_.revision(1));QCOMPARE(QString::fromStdString(w.model_.revision(1)->oid()),older);
        int phase=0,contentReplies=0;bool actualLate=false,selectionQueued=false;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){
            if(r.has_commit_file_context())++contentReplies;
            if(phase==1&&r.has_commit_line_scope()){
                const auto &actual=r.commit_line_scope();
                actualLate=actual.has_query()&&actual.query().oid()==fixed.toStdString()&&actual.query().path_key()=="next.txt"&&actual.status()=="text"&&actual.bytes_verified()&&w.active_&&w.active_->kind==MainWindow::Kind::CommitTreeFileOpenScope&&r.generation()==w.generation_;
                // The real reply has arrived at the fixture observer but not
                // the production consumer. Change the actual selected history
                // row now; the same actual reply is subsequently delivered.
                const auto oldGeneration=w.generation_;w.history_->selectRow(1);
                selectionQueued=w.generation_>oldGeneration&&w.pending_&&w.pending_->kind==MainWindow::Kind::Detail;
                phase=2;
            }
            w.result(r);
        });
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=guard.next(w,phase);if(!d)return;
            if(phase!=0){guard.fail(w,phase,"late old scope opened a modal after actual selection changed");return;}
            auto *table=d->findChild<QTableWidget*>("commitTreeResults");auto *open=d->findChild<QPushButton*>("commitTreeOpenSelected");if(!table||!open){guard.fail(w,phase,"actual fixed-tree selection controls missing");return;}
            for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="next.txt"){table->selectRow(i);if(open->isEnabled()){phase=1;guard.post(w,phase,open,"click");return;}}
            guard.fail(w,phase,"actual historical file row missing");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.commitTree_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==2&&!w.active_&&w.detailOid_==older),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(actualLate&&selectionQueued);QCOMPARE(contentReplies,0);QCOMPARE(w.detailOid_,older);QVERIFY(!QApplication::activeModalWidget());
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read("next.txt"),work);
    }

    void immutableTreeNavigatesFolderAndEmptyFile(){
        QVERIFY(QDir(root_).mkdir("folder"));QVERIFY(write("folder/empty.txt",""));QVERIFY(write("folder/paged.txt",QByteArray("committed line\n").repeated(115)));
        QVERIFY(git({"add","--","folder"}));QVERIFY(git({"commit","-qm","tree fixture"}));QVERIFY(write("folder/paged.txt","dirty\n"));
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        QVERIFY(window.commitTree_->isEnabled());int stage=0;bool paged=false,empty=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();auto *buttons=dialog->findChild<QDialogButtonBox*>();if(!table||!buttons){dialog->reject();return;}
            auto click=[&](const QString &name){for(auto *button:buttons->buttons())if(button->text()==name&&button->isEnabled()){button->click();return true;}return false;};
            auto select=[&](const QString &path){for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()==path){table->selectRow(i);return true;}return false;};
            if(stage==0&&table->columnCount()==3&&select("folder")){++stage;click("打开选中项");return;}
            if(stage==1&&table->columnCount()==3&&select("folder/paged.txt")){++stage;click("打开选中项");return;}
            if(stage==2&&table->columnCount()==2&&table->rowCount()==51){++stage;paged=table->item(0,1)->text()=="committed line";click("后一段");return;}
            if(stage==3&&table->columnCount()==2&&table->rowCount()>0){++stage;paged=paged&&table->item(0,0)->text()=="52";click("返回文件树");return;}
            if(stage==4&&table->columnCount()==3&&select("folder/empty.txt")){++stage;click("打开选中项");return;}
            if(stage==5&&table->columnCount()==2&&table->rowCount()==0){empty=true;++stage;}
            dialog->reject();
        });
        timer.start();window.commitTree_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&empty,30000);timer.stop();
        QCOMPARE(stage,6);QVERIFY(paged);QCOMPARE(read(".git/index"),before);QCOMPARE(read("folder/paged.txt"),QByteArray("dirty\n"));
    }

    void detailMergeParentControlsRefreshExactStatuses(){
        QVERIFY(git({"commit","-qam","clean"}));QVERIFY(git({"branch","side"}));QVERIFY(write("left.txt","left\n",true));QVERIFY(git({"add","left.txt"}));QVERIFY(git({"commit","-qm","left"}));QVERIFY(git({"switch","side"}));QVERIFY(write("right.txt","right\n",true));QVERIFY(git({"add","right.txt"}));QVERIFY(git({"commit","-qm","right"}));QVERIFY(git({"switch","main"}));QVERIFY(git({"merge","--no-ff","-qm","merge","side"}));
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto head=w.detailOid_;
        QCOMPARE(w.parents_->count(),2);QCOMPARE(w.files_->rowCount(),1);QCOMPARE(w.files_->item(0,0)->text(),QString("right.txt"));QCOMPARE(w.files_->item(0,3)->text(),QStringLiteral("新增"));
        w.parents_->setFocus();QTest::keyClick(w.parents_,Qt::Key_End);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.files_->rowCount()==1&&w.files_->item(0,0)->text()=="left.txt",30000);QCOMPARE(w.detailOid_,head);QCOMPARE(w.files_->item(0,3)->text(),QStringLiteral("新增"));QVERIFY(w.pages_->currentWidget()==w.historyPage_&&w.files_->isVisible()&&w.parents_->isVisible());QVERIFY(captureCommonFixture(&w,"GD-060"));
    }
    void commitLineScopeBinaryAndInvalidRangeRealDialogs_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void commitLineScopeBinaryAndInvalidRangeRealDialogs(){
        QFETCH(QString,format);
        const QByteArray binary("a\0b",3),text("first line\nsecond line\n");
        QVERIFY(write("binary.bin",binary,true));QVERIFY(write("fresh.txt",text,true));
        QVERIFY(git({"add","--","binary.bin","fresh.txt"}));QVERIFY(git({"commit","-qm","line scope fixture"}));
        QVERIFY(write("fresh.txt","live unrelated content\n"));const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),live=read("fresh.txt");
        auto blob=[&](const QByteArray &bytes){QByteArray raw="blob "+QByteArray::number(bytes.size());raw.append('\0');raw.append(bytes);return QString::fromLatin1(QCryptographicHash::hash(raw,format=="sha256"?QCryptographicHash::Sha256:QCryptographicHash::Sha1).toHex());};
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        const auto fixed=w.detailOid_;int phase=0,scopeReplies=0,blameReplies=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_commit_line_scope())++scopeReplies;if(r.has_commit_blame())++blameReplies;});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="line scope watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(auto *go=d->findChild<QPushButton*>("commitTreeLineScope")){
                auto *table=d->findChild<QTableWidget*>();if(!table||(phase!=0&&phase!=2)){fail("unexpected actual commit tree");return;}
                const QString name=phase==0?"binary.bin":"fresh.txt";int row=-1;for(int i=0;i<table->rowCount();++i)if(table->item(i,0)&&table->item(i,0)->text()==name){row=i;break;}
                if(row<0){fail("actual selected file missing");return;}table->setCurrentCell(row,0);table->selectRow(row);if(!go->isEnabled()){fail("selected file range entry disabled");return;}
                ++phase;if(!postModal(go,"click"))fail("cannot queue exact selected file range");return;
            }
            if(auto *state=d->findChild<QLabel*>("commitLineScopeState")){
                auto *detail=d->findChild<QLabel*>("commitLineScopeDetail");auto *start=d->findChild<QSpinBox*>("componentBlameStart"),*end=d->findChild<QSpinBox*>("componentBlameEnd");
                auto *status=d->findChild<QLabel*>("componentBlameRangeStatus");auto *run=d->findChild<QPushButton*>("componentBlameRun"),*previous=d->findChild<QPushButton*>("commitBlamePrevious");
                if(!detail||!start||!end||!status||!run||!previous||previous->isEnabled()||!detail->text().contains(fixed)){fail("missing actual fixed file scope metadata/gate");return;}
                if(phase==1){
                    if(!state->text().contains(QStringLiteral("二进制"))||!detail->text().contains(blob(binary))||!detail->text().contains("binary.bin")||run->isEnabled()||start->isEnabled()||end->isEnabled()||blameReplies){fail("binary file enabled a line query or lost metadata");return;}
                    phase=2;if(!postModal(d,"reject"))fail("cannot close binary file scope");return;
                }
                if(phase==3){
                    if(!state->text().contains(QStringLiteral("共 2 行"))||!detail->text().contains(blob(text))||!detail->text().contains("fresh.txt")||!run->isEnabled()){fail("actual text line count mismatch");return;}
                    const auto request=w.id_;end->setValue(3);
                    if(run->isEnabled()||!status->text().contains(QStringLiteral("1 至 2 行"))||!status->text().contains(QStringLiteral("重新选择"))||w.id_!=request||w.active_||blameReplies){fail("invalid range was not retained and blocked");return;}
                    end->setValue(2);if(!run->isEnabled()||w.id_!=request||blameReplies){fail("valid reselection did not restore query action");return;}
                    phase=4;if(!postModal(run,"click"))fail("cannot queue valid selected blame");return;
                }
                fail("unexpected file scope phase");return;
            }
            if(phase==4&&d->windowTitle()==QStringLiteral("固定提交行归属")){
                auto *previous=d->findChild<QPushButton*>("commitBlamePrevious");QTableWidget *origins=nullptr,*annotations=nullptr;
                for(auto *t:d->findChildren<QTableWidget*>()){if(t->columnCount()==6)origins=t;else if(t->columnCount()==3)annotations=t;}
                if(!previous||!origins||!annotations||origins->rowCount()!=1||origins->item(0,5)->toolTip()!=fixed||annotations->rowCount()!=2||annotations->item(0,1)->text()!="first line"||annotations->item(1,1)->text()!="second line"){fail("actual selected fixed lines/attribution mismatch");return;}
                origins->setCurrentCell(0,0);origins->selectRow(0);if(previous->isEnabled()){fail("new file without previous path allowed upward navigation");return;}
                phase=5;if(!postModal(d,"reject"))fail("cannot close actual blame");return;
            }
            fail("unexpected line scope dialog");
        });
        timer.start();deadline.start();QVERIFY(postModal(w.commitTree_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(scopeReplies,1);QCOMPARE(blameReplies,0);QCOMPARE(w.detailOid_,fixed);
        deadline.restart();QVERIFY(postModal(w.commitTree_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==5&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(scopeReplies,2);QCOMPARE(blameReplies,1);QCOMPARE(w.detailOid_,fixed);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("fresh.txt"),live);QCOMPARE(read("binary.bin"),binary);
    }

    void immutableBlameOpensOriginCommit(){
        QVERIFY(write("focus.txt","head\nkeep\nnew\n"));QVERIFY(git({"add","--","focus.txt"}));QVERIFY(git({"commit","-qm","new line"}));
        QVERIFY(write("focus.txt","live only\n"));const auto before=read(".git/index");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);const auto tip=window.detailOid_;
        int phase=0;bool attribution=false,lines=false,previousShown=false,capturedBlame=false,capturedLines=false;QString problem;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="blame watchdog: "+fixtureModalState(window,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](const QString &why){problem=why+"; "+fixtureModalState(window,phase);unwindFixtureModals();};
            auto click=[&](const QString &name,int next){for(auto *button:d->findChildren<QPushButton*>())if(button->text()==name&&button->isEnabled()&&button->isVisible()){phase=next;if(!postModal(button,"click"))fail("cannot queue actual blame button");return;}fail("missing enabled actual blame button: "+name);};
            auto *t=d->findChild<QTableWidget*>();
            if(phase==0&&t&&t->columnCount()==3&&t->rowCount()==1&&t->item(0,0)&&t->item(0,0)->text()=="focus.txt"){t->selectRow(0);click(QStringLiteral("打开选中项"),1);return;}
            if(phase==1&&t&&t->columnCount()==2&&t->rowCount()==3){click(QStringLiteral("查看此段行归属"),2);return;}
            if(phase==2&&d->windowTitle()==QStringLiteral("固定提交行归属")){
                attribution=t&&t->isVisible()&&t->columnCount()==6&&t->rowCount()==2&&t->item(0,0)&&t->item(0,4)&&t->item(1,0)&&t->item(1,4)&&t->item(0,0)->text()=="1-2"&&t->item(0,4)->text()=="base"&&t->item(1,0)->text()=="3"&&t->item(1,4)->text()=="new line";
                if(!attribution){fail("actual immutable blame attribution mismatch");return;}capturedBlame=captureCommonFixture(d,"GD-061");if(!capturedBlame){fail("GD061 actual viewport capture failed");return;}click(QStringLiteral("切换行注释"),3);return;
            }
            if(phase==3&&d->windowTitle()==QStringLiteral("行注释")){
                for(auto *v:d->findChildren<QTableWidget*>())if(v->isVisible()&&v->columnCount()==3&&v->rowCount()==3&&v->item(0,1)&&v->item(2,1)&&v->item(2,2)&&v->item(0,1)->text()=="head"&&v->item(2,1)->text()=="new"&&v->item(2,2)->text()==tip)lines=true;
                if(!lines){fail("actual annotated source lines mismatch");return;}capturedLines=captureCommonFixture(d,"GD-062");if(!capturedLines){fail("GD062 actual viewport capture failed");return;}click(QStringLiteral("切换逐行追溯"),4);return;
            }
            if(phase==4&&d->windowTitle()==QStringLiteral("固定提交行归属")&&t&&t->isVisible()&&t->columnCount()==6&&t->rowCount()==2){t->selectRow(1);click(QStringLiteral("追溯上一个版本"),5);return;}
            if(phase==5&&d->windowTitle()==QStringLiteral("上一个版本")){
                previousShown=t&&t->rowCount()>0&&t->item(0,1)&&t->item(0,1)->text()=="head";
                if(!previousShown){fail("actual previous version mismatch");return;}click(QStringLiteral("返回原选区"),6);return;
            }
            if(phase==6&&d->windowTitle()==QStringLiteral("固定提交行归属")&&t&&t->isVisible()&&t->rowCount()==2){t->selectRow(0);click(QStringLiteral("打开来源提交"),7);return;}
        });
        timer.start();QVERIFY(postModal(window.commitTree_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==7&&!window.active_&&window.detailOid_!=tip),qPrintable(fixtureModalState(window,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(attribution&&lines&&previousShown&&capturedBlame&&capturedLines);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("live only\n"));
    }

    void historySplitDraftUsesActualPathsInvalidatesAndNeverWrites(){
        QVERIFY(write("second.txt","second\n",true));QVERIFY(git({"add","second.txt"}));QVERIFY(git({"commit","-qm","two paths"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),work=read("focus.txt"),other=read("second.txt");MainWindow w;w.resize(1100,650);w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);const auto oid=w.detailOid_;int stage=0;bool bound=false,invalid=false,groups=false,keyboard=false,newPlan=false,blocked=false,captured=false;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto *table=d->findChild<QTableWidget*>("historySplitPaths");auto *commit=d->findChild<QLabel*>("historySplitCommit");auto *result=d->findChild<QLabel*>("historySplitResult");auto *go=d->findChild<QPushButton*>("historySplitCalculate");auto *apply=d->findChild<QPushButton*>("historySplitWriteBlocked");
            if(!table||!commit||!result||!go||!apply){d->reject();return;}
            if(stage==0){bound=table->rowCount()==2&&commit->text().contains(oid);if(!bound){d->reject();return;}
                QSet<QByteArray> paths;for(int i=0;i<table->rowCount();++i)paths.insert(table->item(i,0)->data(Qt::UserRole).toByteArray());bound&=paths==QSet<QByteArray>{"focus.txt","second.txt"};
                invalid=!go->isEnabled()&&!apply->isEnabled();table->setCurrentCell(0,0);table->setFocus();QTest::keyClick(table,Qt::Key_Space);keyboard=table->item(0,0)->checkState()==Qt::Checked&&go->isEnabled();if(!keyboard){d->reject();return;}go->click();
                const auto old=result->text();groups=old.contains(QStringLiteral("第 1 组 1 路径"))&&old.contains(QStringLiteral("第 2 组 1 路径"))&&table->item(0,2)->text()!=table->item(1,2)->text();
                table->item(1,0)->setCheckState(Qt::Checked);invalid&=!go->isEnabled()&&result->text().contains(QStringLiteral("旧草稿已失效"))&&table->item(0,2)->text()==QStringLiteral("尚未生成");
                table->item(0,0)->setCheckState(Qt::Unchecked);go->click();newPlan=result->text()!=old&&result->text().contains(QStringLiteral("输入指纹"))&&!apply->isEnabled();if(groups&&newPlan)captured=captureCommonFixture(d,"GD-044");++stage;d->reject();return;
            }
            if(stage==1){blocked=!go->isEnabled()&&!apply->isEnabled()&&result->text().contains(QStringLiteral("根提交"));++stage;d->reject();}
        });timer.start();w.historyEditPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==1&&!w.active_,30000);QVERIFY(bound&&invalid&&groups&&keyboard&&newPlan&&captured);
        w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);w.historyEditPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!w.active_,30000);timer.stop();QVERIFY(blocked);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("focus.txt"),work);QCOMPARE(read("second.txt"),other);QCOMPARE(w.size(),QSize(1100,650));
    }

    void replayRangeChecksNewBaseOrdersExactCommitsAndBlocksMerge(){
        QVERIFY(git({"commit","-qam","clean"}));const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(git({"switch","-qc","series"}));QVERIFY(write("one.txt","one\n",true));QVERIFY(git({"add","one.txt"}));QVERIFY(git({"commit","-qm","first source"}));const auto first=QString::fromUtf8(read(".git/refs/heads/series")).trimmed();
        QVERIFY(write("two.txt","two\n",true));QVERIFY(git({"add","two.txt"}));QVERIFY(git({"commit","-qm","second source"}));const auto second=QString::fromUtf8(read(".git/refs/heads/series")).trimmed();QVERIFY(git({"switch","-qc","onto","main"}));QVERIFY(write("newbase.txt","newbase\n",true));QVERIFY(git({"add","newbase.txt"}));QVERIFY(git({"commit","-qm","new base"}));const auto onto=QString::fromUtf8(read(".git/refs/heads/onto")).trimmed();
        QVERIFY(git({"switch","-qc","merged","series"}));QVERIFY(git({"merge","--no-ff","-qm","merge fixture","onto"}));const auto merged=QString::fromUtf8(read(".git/refs/heads/merged")).trimmed();QVERIFY(git({"switch","series"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/series"),work=read("focus.txt"),mergeRef=read(".git/refs/heads/merged"),ontoRef=read(".git/refs/heads/onto");MainWindow w;w.resize(1100,650);w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;bool exact=false,blocked=false,captured=false;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(stage==0||stage==2){auto *a=d->findChild<QComboBox*>("replayRangeStart");auto *b=d->findChild<QComboBox*>("replayRangeEnd");auto *c=d->findChild<QComboBox*>("replayOnto");auto *go=d->findChild<QPushButton*>("replayQueryButton");if(!a||!b||!c||!go){d->reject();return;}
                a->setCurrentIndex(a->findData(base));b->setCurrentIndex(b->findData(stage==0?second:merged));c->setCurrentIndex(c->findData(onto));++stage;go->click();return;}
            if(stage==1||stage==3){auto *rows=d->findChild<QTableWidget*>("replayOriginalRows");auto *baseLabel=d->findChild<QLabel*>("replayVerifiedBase");auto *status=d->findChild<QLabel*>("replayRangeStatus");auto *impact=d->findChild<QLabel*>("replayRefImpact");auto *apply=d->findChild<QPushButton*>("replayApplyBlocked");if(!rows||!baseLabel||!status||!impact||!apply){d->reject();return;}
                if(stage==1){exact=rows->rowCount()==2&&rows->item(0,1)->text()==first&&rows->item(1,1)->text()==second&&rows->item(0,2)->text()=="first source"&&rows->item(1,2)->text()=="second source"&&baseLabel->text().contains(onto)&&status->text().contains(QStringLiteral("完整线性区间"))&&impact->text().contains(QStringLiteral("未生成"))&&!apply->isEnabled();if(exact)captured=captureCommonFixture(d,"GD-045");++stage;d->reject();return;}
                blocked=status->text().contains(merged)&&status->text().contains(QStringLiteral("合并提交"))&&!apply->isEnabled();for(int i=0;i<rows->rowCount();++i)if(rows->item(i,1)->text()==merged)blocked&=rows->item(i,3)->text()==QStringLiteral("阻塞");++stage;d->reject();
            }
        });timer.start();w.replayPlan_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!w.active_,30000);QVERIFY(exact&&captured);w.replayPlan_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();QVERIFY(blocked);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/series"),tip);QCOMPARE(read(".git/refs/heads/merged"),mergeRef);QCOMPARE(read(".git/refs/heads/onto"),ontoRef);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFile::exists(QDir(root_).filePath("newbase.txt")));QCOMPARE(w.size(),QSize(1100,650));
    }

    void nativeExperimentalDialogsShowVerifiedPrivateOidsAndNoApply(){
        QVERIFY(git({"commit","-qam","clean"}));const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(write("one file.txt","one\n",true));QVERIFY(write("two.txt","two\n",true));QVERIFY(git({"add","--","one file.txt","two.txt"}));QVERIFY(git({"commit","-qm","split fixture"}));const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"switch","-qc","onto","main~1"}));QVERIFY(write("onto.txt","onto\n",true));QVERIFY(git({"add","onto.txt"}));QVERIFY(git({"commit","-qm","onto fixture"}));const auto onto=QString::fromUtf8(read(".git/refs/heads/onto")).trimmed();QVERIFY(git({"switch","main"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),ref=read(".git/refs/heads/main"),other=read(".git/refs/heads/onto"),one=read("one file.txt"),two=read("two.txt");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
#ifdef Q_OS_LINUX
        const bool native=w.gitVersion_->text().startsWith("git version 2.56.");
#else
        const bool native=false;
#endif
        int stage=0;bool splitReady=false,replayReady=false,splitObserved=false,replayObserved=false,splitCapture=false,replayCapture=false;QTimer driver;driver.setInterval(25);connect(&driver,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(stage==0){auto *table=d->findChild<QTableWidget*>("historySplitPaths");auto *calculate=d->findChild<QPushButton*>("historySplitCalculate");auto *go=d->findChild<QPushButton*>("historySplitNativePreview");if(!table||!calculate||!go||table->rowCount()!=2){d->reject();return;}
                for(int i=0;i<table->rowCount();++i)if(table->item(i,0)->text()=="two.txt")table->item(i,0)->setCheckState(Qt::Checked);calculate->click();splitReady=go->isEnabled()==native;stage=native?1:2;if(native&&go->isEnabled())go->click();else d->reject();return;}
            if(stage==1){auto *rows=d->findChild<QTableWidget*>("nativeSplitVerifiedPaths");auto *ids=d->findChild<QLabel*>("nativeSplitGeneratedIds");auto *printed=d->findChild<QLabel*>("nativeSplitPrintedRef");auto *apply=d->findChild<QPushButton*>("nativeSplitWriteBlocked");if(rows&&ids&&printed&&apply){splitObserved=rows->rowCount()==2&&rows->item(0,0)->text()=="one file.txt"&&rows->item(1,0)->text()=="two.txt"&&ids->text().contains(base)&&printed->text().contains(tip)&&!apply->isEnabled();if(splitObserved)splitCapture=captureCommonFixture(d,"GD-044-native");}++stage;d->reject();return;}
            if(stage==2){auto *a=d->findChild<QComboBox*>("replayRangeStart");auto *b=d->findChild<QComboBox*>("replayRangeEnd");auto *c=d->findChild<QComboBox*>("replayOnto");auto *go=d->findChild<QPushButton*>("replayQueryButton");if(!a||!b||!c||!go){d->reject();return;}a->setCurrentIndex(a->findData(base));b->setCurrentIndex(b->findData(tip));c->setCurrentIndex(c->findData(onto));++stage;go->click();return;}
            if(stage==3){auto *go=d->findChild<QPushButton*>("replayNativePreview");if(!go){d->reject();return;}replayReady=go->isEnabled()==native;stage=native?4:5;if(native&&go->isEnabled())go->click();else d->reject();return;}
            if(stage==4){auto *rows=d->findChild<QTableWidget*>("nativeReplayActualCommits");auto *printed=d->findChild<QLabel*>("nativeReplayPrintedRef");auto *apply=d->findChild<QPushButton*>("nativeReplayWriteBlocked");if(rows&&printed&&apply&&rows->rowCount()==1){const auto generated=rows->item(0,1)->text();replayObserved=rows->item(0,0)->text()==tip&&generated!=tip&&generated.size()==tip.size()&&rows->item(0,2)->text().size()==tip.size()&&printed->text().contains(generated)&&printed->text().contains("refs/heads/gitdock-experimental-preview")&&!apply->isEnabled();if(replayObserved)replayCapture=captureCommonFixture(d,"GD-045-native");}++stage;d->reject();}
        });w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==tip,30000);driver.start();w.historyEditPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!w.active_,30000);QVERIFY(splitReady);if(native)QVERIFY(splitObserved&&splitCapture);
        w.replayPlan_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==5&&!w.active_,30000);driver.stop();QVERIFY(replayReady);if(native)QVERIFY(replayObserved&&replayCapture);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/refs/heads/onto"),other);QCOMPARE(read("one file.txt"),one);QCOMPARE(read("two.txt"),two);QVERIFY(!QFile::exists(QDir(root_).filePath("onto.txt")));
    }

    void singleCommitPreviewShowsRealSourceAndTemporaryRevertMessage(){
        QVERIFY(git({"commit","-qam","clean"}));QVERIFY(git({"branch","side"}));QVERIFY(write("mainchange.txt","main change\n",true));QVERIFY(git({"add","mainchange.txt"}));QVERIFY(git({"commit","-qm","main change"}));const auto tipOid=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"switch","side"}));QVERIFY(write("incoming.txt","incoming\n",true));QVERIFY(git({"add","incoming.txt"}));QVERIFY(git({"commit","-qm","incoming change"}));const auto side=QString::fromUtf8(read(".git/refs/heads/side")).trimmed();QVERIFY(git({"switch","main"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),work=read("focus.txt"),branch=read(".git/refs/heads/side");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;bool pick=false,revert=false,capturedPick=false,capturedRevert=false;QTimer timer;timer.setInterval(20);connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto *table=d->findChild<QTableWidget*>("singleReplayPreviewPaths");auto *write=d->findChild<QPushButton*>("singleReplayWriteBlocked");auto *footer=d->findChild<QDialogButtonBox*>();if(!table||!write||!footer||!footer->isAncestorOf(write)||!write->isVisible()||write->visibleRegion().boundingRect().height()<write->height()-2){d->reject();return;}
            if(stage==0){pick=table->rowCount()==1&&table->item(0,0)->text()=="incoming.txt"&&table->item(0,1)->text()==QStringLiteral("新增")&&!write->isEnabled();if(pick)capturedPick=captureCommonFixture(d,"GD-041");++stage;d->reject();return;}
            auto *choice=d->findChild<QCheckBox*>("revertDraftChoice");auto *message=d->findChild<QTextEdit*>("revertTemporaryMessage");if(choice&&message&&!message->isEnabled()){choice->click();message->setPlainText("temporary revert explanation");auto *pane=d->findChild<QWidget*>("revertDraftPane");revert=table->rowCount()==1&&table->item(0,0)->text()=="mainchange.txt"&&table->item(0,1)->text()==QStringLiteral("删除")&&message->isEnabled()&&message->toPlainText()=="temporary revert explanation"&&!write->isEnabled()&&pane&&pane->parentWidget()==d&&pane->isAncestorOf(choice)&&pane->isAncestorOf(message)&&choice->isVisible()&&message->isVisible()&&message->visibleRegion().boundingRect().height()>=message->height()-2&&message->width()>d->width()/2;if(revert)capturedRevert=captureCommonFixture(d,"GD-042");}++stage;d->reject();
        });
        w.openListedDetail(side);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==side,30000);timer.start();w.cherryPickPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==1&&!w.active_,30000);QVERIFY(pick&&capturedPick);
        w.openListedDetail(tipOid);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==tipOid,30000);w.revertPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!w.active_,30000);timer.stop();QVERIFY(revert&&capturedRevert);QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/side"),branch);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFile::exists(QDir(root_).filePath("incoming.txt")));QVERIFY(w.commitMessageDraft_.isEmpty());
    }

    void commitDetailSimulatesPickAndRevert(){
        QVERIFY(git({"commit","-qm","change"}));const auto before=read(".git/index"),worktree=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);
        bool picked=false,reverted=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();
            if(table&&dialog->windowTitle()=="拣选提交模拟（只读）")picked=table->rowCount()==0;
            if(table&&dialog->windowTitle()=="还原提交模拟（只读）")reverted=table->rowCount()==1&&table->item(0,0)->text()=="focus.txt"&&table->item(0,1)->text()=="修改";
            dialog->reject();
        });
        timer.start();window.cherryPickPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&picked,30000);
        window.revertPreview_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&reverted,30000);timer.stop();
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),worktree);
    }

    void branchComparisonReordersAndReviewsDraftWithoutWrites(){
        QVERIFY(git({"switch","-qc","right"}));QVERIFY(git({"commit","-qm","first"}));
        QVERIFY(git({"commit","--allow-empty","-qm","second"}));
        const auto before=read(".git/index"),worktree=read("focus.txt");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;
        window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int stage=0;bool verified=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto click=[&](const QString &name){for(auto *button:dialog->findChildren<QPushButton*>())
                if(button->text()==name&&button->isEnabled()){button->click();return true;}return false;};
            if(stage==0){auto combos=dialog->findChildren<QComboBox*>();if(combos.size()!=2){dialog->reject();return;}
                for(auto *combo:combos){const auto branch=combo->accessibleName()=="左侧分支"?QString("refs/heads/main"):QString("refs/heads/right");
                    for(int i=0;i<combo->count();++i)if(combo->itemText(i).contains(branch)){combo->setCurrentIndex(i);break;}}
                ++stage;click("开始比较");return;}
            if(stage==1){++stage;if(!click("变基草稿（右到左）"))dialog->reject();return;}
            if(stage==2){auto *list=dialog->findChild<QListWidget*>();auto *actions=dialog->findChild<QComboBox*>();
                if(!list||!actions||list->count()!=2){dialog->reject();return;}
                list->setCurrentRow(1);click("上移");if(!list->item(0)->text().contains("second")){dialog->reject();return;}
                list->setCurrentRow(1);actions->setCurrentText("fixup");click("设置动作");
                ++stage;click("复核草稿");return;}
            if(stage==3){auto *box=qobject_cast<QMessageBox*>(dialog);verified=box&&box->text().contains("保留 1 组")&&box->text().contains("未执行变基");++stage;}
            dialog->reject();
        });
        timer.start();window.branchCompare_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&verified,30000);timer.stop();
        QCOMPARE(stage,4);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),worktree);
    }

    void branchProtectionPrivateDeleteRetainsSourceAndTracking(){
        QVERIFY(git({"branch","merged"}));QVERIFY(git({"commit","-qam","current"}));QVERIFY(git({"update-ref","refs/remotes/origin/main","HEAD"}));
        const auto ref=read(".git/refs/heads/merged"),remote=read(".git/refs/remotes/origin/main"),index=read(".git/index");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("删除本地分支预演")){auto *c=d->findChild<QComboBox*>("branchProtectionSelection");if(c){c->setCurrentText("refs/heads/merged");++stage;click("检查分支保护条件");}return;}
            if(d->windowTitle()!=QStringLiteral("分支保护条件与结果"))return;
            auto *state=d->findChild<QLabel*>("branchProtectionStatus");if(stage==1&&state&&state->text().contains(QStringLiteral("检查通过"))){++stage;click("确认私有引用预演");return;}
            if(stage==2&&state&&state->text().contains(QStringLiteral("私有引用回读通过"))){++stage;d->reject();}
        });timer.start();auto *b=w.findChild<QPushButton*>("branchProtectionButton");QVERIFY(b);b->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!w.active_,30000);timer.stop();QCOMPARE(read(".git/refs/heads/merged"),ref);QCOMPARE(read(".git/refs/remotes/origin/main"),remote);QCOMPARE(read(".git/index"),index);
    }
#if defined(Q_OS_UNIX)
    void durableBackupActualFileSelectionPublicationAndReopen(){
        QVERIFY(git({"commit","-qam","second"}));QVERIFY(write("focus.txt","staged\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","live\n"));
        const auto head=read(".git/refs/heads/main"),index=read(".git/index");const auto parent=temp_.filePath("durable-backup-output");QVERIFY(QDir().mkpath(parent));const auto path=QDir(parent).filePath("saved.gda");
#if defined(Q_OS_LINUX)
        const auto targetParent=temp_.filePath("new-restore-parent");QVERIFY(QDir().mkpath(targetParent));const auto target=QDir(targetParent).filePath("restored");
#endif

        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.pages_->setCurrentWidget(w.historyPage_);w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        int stage=0;QString lastModal,problem;bool timedOut=false;bool independentVerified=false;int acceptedExisting=0;FixtureFileChooser existingChooser;
#if defined(Q_OS_LINUX)
        QPointer<QFileDialog> directoryChooser;QElapsedTimer directoryWait;bool directorySubmitted=false;bool directoryRetried=false;bool directoryAcceptRetried=false;qint64 directorySubmitAt=0;
#endif
        auto failModal=[&](QDialog *d){if(!timedOut){timedOut=true;problem=QStringLiteral("Backup flow failed: ")+fixtureModalState(w,stage);qWarning().noquote()<<problem;}
            // Direct rejection of the active real modal unwinds its nested
            // event loop. Do not keep scheduling reject or waiting 60s again
            // after an already failed selection.
            d->reject();};
        QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(timedOut||deadline.elapsed()>60000){failModal(d);return;}
            if(lastModal!=d->windowTitle()){lastModal=d->windowTitle();qInfo()<<"Backup flow stage"<<stage<<"modal"<<lastModal;}
            auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){QMetaObject::invokeMethod(b,"click",Qt::QueuedConnection);return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("重置影响草稿 · 只读")){++stage;click("创建并独立校验私有备份预演");return;}
            if(stage==1&&d->windowTitle()==QStringLiteral("私有备份独立核验")){++stage;click("持久化新备份");return;}
            if(stage==2&&qobject_cast<QFileDialog*>(d)){auto *f=qobject_cast<QFileDialog*>(d);f->setDirectory(parent);f->selectFile(QFileInfo(path).fileName());if(f->selectedFiles()!=QStringList{path})return;++stage;QMetaObject::invokeMethod(f,"accept",Qt::QueuedConnection);return;}
            if((stage==5||stage==10)&&qobject_cast<QFileDialog*>(d)){
                // CI59 Linux reached the actual existing-file dialog and
                // stalled at stage 5: resetting its asynchronous filesystem
                // model every timer tick prevented a stable exact selection.
                // Reuse the bounded real filename/accept-button validator.
                // Only advance after QDialog::accepted verifies the actual
                // existing canonical archive, never when input was queued.
                auto *f=qobject_cast<QFileDialog*>(d);const int selecting=stage;
                if(existingChooser.dialog!=f)connect(f,&QDialog::rejected,&w,[&,selecting]{
                    if(!timedOut&&stage==selecting){timedOut=true;problem=QStringLiteral("Existing archive chooser closed without accepted verified path: ")+fixtureModalState(w,stage);qWarning().noquote()<<problem;}
                });
                if(!existingChooser.drive(f,path,false,&w,[&,selecting]{
                    if(stage!=selecting||timedOut){timedOut=true;problem=QStringLiteral("Unexpected late archive chooser acceptance");return;}
                    ++acceptedExisting;++stage;
                },[&]{timedOut=true;problem=QStringLiteral("Archive path changed at actual chooser acceptance");qWarning().noquote()<<problem;})){
                    qWarning().noquote()<<"Existing archive chooser selection/acceptance did not verify"<<f->fileMode()<<f->selectedFiles().size();
                    failModal(f);
                }
                return;
            }
            if(stage==3&&qobject_cast<QMessageBox*>(d)){
                auto *m=identifiedMessage(d,"durableBackupExportConsent",QStringLiteral("确认持久化本地备份"));
                if(!m||m->icon()!=QMessageBox::Question||!m->text().contains(path)||!m->text().contains(QStringLiteral("新文件，不自动上传或重置"))||
                   !m->button(QMessageBox::No)||m->defaultButton()!=m->button(QMessageBox::No)||!m->button(QMessageBox::Yes)||!m->button(QMessageBox::Yes)->isEnabled()){failModal(d);return;}
                ++stage;if(!postModal(m->button(QMessageBox::Yes),"click"))failModal(d);return;
            }
            if(stage==4&&qobject_cast<QMessageBox*>(d)){
                auto *m=identifiedMessage(d,"durableBackupExportReceipt",QStringLiteral("持久备份结果"));
                if(!m||!m->text().contains(QStringLiteral("已原子发布"))||!m->text().contains(path)||!QFileInfo(path).isFile()||!m->button(QMessageBox::Close)){failModal(d);return;}
                ++stage;if(!postModal(m->button(QMessageBox::Close),"click"))failModal(d);return;
            }
            if(stage==6&&qobject_cast<QMessageBox*>(d)){
                auto *m=identifiedMessage(d,"durableBackupReadConsent",QStringLiteral("允许读取所选备份"));
                if(!m||m->icon()!=QMessageBox::Question||!m->text().contains(QFileInfo(path).canonicalFilePath())||
                   !m->text().contains(QStringLiteral("不创建恢复目录，也不执行重置"))||!m->button(QMessageBox::No)||
                   m->defaultButton()!=m->button(QMessageBox::No)||!m->button(QMessageBox::Yes)||!m->button(QMessageBox::Yes)->isEnabled()){failModal(d);return;}
                ++stage;if(!postModal(m->button(QMessageBox::Yes),"click"))failModal(d);return;
            }
            if(stage==7&&d->windowTitle()==QStringLiteral("本地备份内容核验 · 只读")){++stage;click("独立恢复校验（仅私有临时目录）");return;}
            if(stage==8&&qobject_cast<QMessageBox*>(d)){
                const auto *m=identifiedMessage(d,"durableBackupIndependentReceipt",QStringLiteral("持久备份独立恢复核验"));
                const auto rawDigest=QString::fromLatin1(QCryptographicHash::hash(index,QCryptographicHash::Sha256).toHex());
                independentVerified=m&&m->button(QMessageBox::Close)&&m->text().contains(QStringLiteral("全新私有仓库独立恢复并核验"))&&
                    m->text().contains(QString::fromUtf8(head).trimmed())&&m->text().contains(rawDigest)&&
                    m->text().contains(QStringLiteral("持久备份保持不变"));
                if(!independentVerified){failModal(d);return;}
                ++stage;QMetaObject::invokeMethod(d,"reject",Qt::QueuedConnection);return;
            }
#if defined(Q_OS_LINUX)
            if(stage==11&&qobject_cast<QMessageBox*>(d)){
                auto *m=identifiedMessage(d,"durableBackupReadConsent",QStringLiteral("允许读取所选备份"));
                if(!m||m->icon()!=QMessageBox::Question||!m->text().contains(QFileInfo(path).canonicalFilePath())||
                   !m->text().contains(QStringLiteral("不创建恢复目录，也不执行重置"))||!m->button(QMessageBox::No)||
                   m->defaultButton()!=m->button(QMessageBox::No)||!m->button(QMessageBox::Yes)||!m->button(QMessageBox::Yes)->isEnabled()){failModal(d);return;}
                ++stage;if(!postModal(m->button(QMessageBox::Yes),"click"))failModal(d);return;
            }
            if(stage==12&&d->windowTitle()==QStringLiteral("本地备份内容核验 · 只读")){++stage;click("恢复到全新独立仓库（先复核）");return;}
            if(stage==13&&qobject_cast<QFileDialog*>(d)){
                auto *f=qobject_cast<QFileDialog*>(d);
                const auto canonicalTarget=QFileInfo(targetParent).canonicalFilePath();
                if(directoryChooser!=f){
                    directoryChooser=f;directoryWait.start();directorySubmitted=false;directoryRetried=false;directoryAcceptRetried=false;directorySubmitAt=0;
                    if(f->fileMode()!=QFileDialog::Directory||canonicalTarget.isEmpty()){failModal(f);return;}
                    // Navigate once, not every 10ms: repeated setDirectory
                    // resets the asynchronous QFileSystemModel on Linux.
                    f->setDirectory(canonicalTarget);
                    f->selectFile(canonicalTarget);
                    connect(f,&QDialog::accepted,&w,[&]{if(stage==13)++stage;});
                    connect(f,&QDialog::rejected,&w,[&]{if(stage==13&&!timedOut){timedOut=true;qWarning()<<"Directory chooser rejected without accepted selection";}});
                    return;
                }
                if(directoryWait.elapsed()>10000){qWarning()<<"Directory chooser did not accept the verified selection"<<f->fileMode()<<f->selectedFiles().size();failModal(f);return;}
                const auto selected=f->selectedFiles();
                if(directorySubmitted){
                    // A first accept may finish navigating rather than
                    // closing on some backends. Retry the real validator
                    // once only if its selected directory is still exact.
                    if(!directoryAcceptRetried&&directoryWait.elapsed()-directorySubmitAt>1000&&selected.size()==1&&QFileInfo(selected.first()).isDir()&&QFileInfo(selected.first()).canonicalFilePath()==canonicalTarget){
                        directoryAcceptRetried=true;QMetaObject::invokeMethod(f,"accept",Qt::QueuedConnection);
                    }
                    return;
                }
                if(selected.size()!=1||!QFileInfo(selected.first()).isDir()||QFileInfo(selected.first()).canonicalFilePath()!=canonicalTarget){
                    // Some widget backends update selection only after the
                    // filesystem model has loaded. On the single retry use
                    // the actual filename input (absolute directory path).
                    if(!directoryRetried&&directoryWait.elapsed()>1000){
                        directoryRetried=true;
                        if(auto *edit=f->findChild<QLineEdit*>(QStringLiteral("fileNameEdit"))){
                            edit->setFocus();edit->selectAll();QTest::keyClicks(edit,canonicalTarget);
                        }else f->selectFile(canonicalTarget);
                    }
                    return;
                }
                // Use the real enabled accept control; QFileDialog's own
                // directory validation still decides whether to close.
                if(auto *box=f->findChild<QDialogButtonBox*>()){
                    for(auto *button:box->buttons())if(box->buttonRole(button)==QDialogButtonBox::AcceptRole&&button->isEnabled()){
                        directorySubmitted=true;directorySubmitAt=directoryWait.elapsed();QMetaObject::invokeMethod(button,"click",Qt::QueuedConnection);return;
                    }
                }
                // Native widget backend can expose accept without a button;
                // accept validates the actual selected directory, unlike
                // forcing the generic dialog result to Accepted.
                if(directoryWait.elapsed()>1000){directorySubmitted=true;directorySubmitAt=directoryWait.elapsed();QMetaObject::invokeMethod(f,"accept",Qt::QueuedConnection);}
                return;
            }
            if(stage==14&&d->windowTitle()==QStringLiteral("新目录名称")){auto *input=qobject_cast<QInputDialog*>(d);input->setTextValue("restored");++stage;QMetaObject::invokeMethod(input,"accept",Qt::QueuedConnection);return;}
            if(stage==15&&d->windowTitle()==QStringLiteral("恢复分支草稿")){auto *input=qobject_cast<QInputDialog*>(d);input->setTextValue("recovered");++stage;QMetaObject::invokeMethod(input,"accept",Qt::QueuedConnection);return;}
            if(stage==16&&d->windowTitle()==QStringLiteral("确认创建全新独立恢复仓库")){auto *m=qobject_cast<QMessageBox*>(d);if(!QFileInfo::exists(target)){++stage;QMetaObject::invokeMethod(m->button(QMessageBox::Yes),"click",Qt::QueuedConnection);}return;}
            if(stage==17&&d->windowTitle()==QStringLiteral("新目录恢复结果")){auto *m=qobject_cast<QMessageBox*>(d);if(m&&m->text().contains(QStringLiteral("已不可覆盖发布"))&&QFileInfo::exists(target))++stage;
                else qWarning()<<"Restore publication did not report exact verified result";
                QMetaObject::invokeMethod(d,"reject",Qt::QueuedConnection);return;}
#endif
        });timer.start();w.resetRisk_->click();QTRY_VERIFY_WITH_TIMEOUT(timedOut||(stage==5&&!w.active_),60000);QVERIFY2(!timedOut,"durable backup export modal stalled");QFile archive(path);QVERIFY(archive.open(QIODevice::ReadOnly));const auto before=archive.readAll();archive.close();QVERIFY(before.startsWith("GDBA"));
        deadline.restart();w.requestBackupInspection();QTRY_VERIFY_WITH_TIMEOUT(timedOut||(stage==9&&!w.active_),60000);QVERIFY2(!timedOut,qPrintable(problem));QVERIFY(independentVerified);QCOMPARE(acceptedExisting,1);
#if defined(Q_OS_LINUX)
        stage=10;deadline.restart();w.requestBackupInspection();QTRY_VERIFY_WITH_TIMEOUT(timedOut||(stage==18&&!w.active_),60000);QVERIFY2(!timedOut,qPrintable(problem));QCOMPARE(acceptedExisting,2);
        QFile live(QDir(target).filePath("focus.txt")),physical(QDir(target).filePath(".git/raw-index-archive")),restoredHead(QDir(target).filePath(".git/HEAD"));
        QVERIFY(live.open(QIODevice::ReadOnly));QCOMPARE(live.readAll(),QByteArray("live\n"));QVERIFY(physical.open(QIODevice::ReadOnly));QCOMPARE(physical.readAll(),index);QVERIFY(restoredHead.open(QIODevice::ReadOnly));QCOMPARE(restoredHead.readAll(),QByteArray("ref: refs/heads/recovered\n"));
#endif
        timer.stop();QVERIFY(archive.open(QIODevice::ReadOnly));QCOMPARE(archive.readAll(),before);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),QByteArray("live\n"));
    }
#if defined(Q_OS_LINUX)
    void externalResetReadbackActualFixture_data(){
        QTest::addColumn<bool>("mismatch");QTest::newRow("sha1")<<false;QTest::newRow("sha256")<<false;QTest::newRow("sha1-mismatch")<<true;QTest::newRow("sha256-mismatch")<<true;
    }
    void externalResetReadbackActualFixture(){
        QFETCH(bool,mismatch);QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"commit","-qam","second"}));
        QVERIFY(write("focus.txt","staged GD212\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","live GD212\n"));
        const auto oldHead=read(".git/refs/heads/main"),oldIndex=read(".git/index"),oldLive=read("focus.txt");
        QTemporaryDir backup;QVERIFY(backup.isValid());const auto parent=QFileInfo(backup.path()).canonicalFilePath();QVERIFY(!parent.isEmpty());const auto file=QDir(parent).filePath("before.gda");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.pages_->setCurrentWidget(w.historyPage_);w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        const auto target=w.detailOid_;int stage=0;QByteArray afterHead,afterIndex,afterLive,archiveBytes;QString problem;
        QPointer<QDialog> acted;QPointer<QFileDialog> chooser;QElapsedTimer elapsed,saveWait;int inputs=0,accepts=0;qint64 lastInput=0,lastSubmit=0;bool submitted=false;
        QTimer timer,watchdog;timer.setInterval(15);watchdog.setSingleShot(true);
        auto fail=[&](const QString &why){if(problem.isEmpty()){problem=why+"; "+fixtureModalState(w,stage);qWarning().noquote()<<"external reset fixture"<<problem;}unwindFixtureModals();};
        auto step=[&](int phase,const char *description){qInfo().noquote()<<"external reset fixture"<<stage<<description;stage=phase;};
        auto click=[&](QAbstractButton *button){if(!button||!button->isEnabled()||!postModal(button,"click"))fail("actual control unavailable or cannot queue action");};
        auto byText=[](QDialog *d,const QString &text)->QPushButton*{for(auto *button:d->findChildren<QPushButton*>())if(button->text()==text)return button;return nullptr;};
        auto exactSave=[&](QFileDialog *f){return f&&f->selectedFiles()==QStringList{file}&&!QFileInfo::exists(file)&&!QFileInfo(file).isSymLink();};
        connect(&watchdog,&QTimer::timeout,&w,[&]{fail("independent external reset fixture modal watchdog");});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&elapsed.elapsed()>50000)fail("external reset fixture phase deadline");
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(stage==2){
                auto *f=qobject_cast<QFileDialog*>(d);
                if(!f||f->acceptMode()!=QFileDialog::AcceptSave||f->fileMode()!=QFileDialog::AnyFile||QFileInfo::exists(file)){fail("actual new file chooser scope mismatch");return;}
                if(chooser!=f){
                    chooser=f;saveWait.start();inputs=accepts=0;lastInput=lastSubmit=0;submitted=false;
                    f->setDirectory(parent);
                    connect(f,&QDialog::accepted,&w,[&,f]{if(!exactSave(f)){fail("actual save chooser accepted wrong or occupied path");return;}step(3,"exact new archive filename accepted");});
                    return;
                }
                const auto now=saveWait.elapsed();if(now>10000){fail("actual save chooser model/accept deadline");return;}
                if(submitted){if(now-lastSubmit<1000)return;submitted=false;if(accepts>=2){fail("actual enabled save button did not accept");return;}}
                // The second data row can share Qt's remembered directory.
                // Let the real model settle; do not replace it every tick.
                if(inputs==0||!exactSave(f)){
                    if(inputs>=3||now-lastInput<250+(inputs?500:0))return;
                    auto *edit=f->findChild<QLineEdit*>(QStringLiteral("fileNameEdit"));
                    if(!edit||!edit->isVisible()||!edit->isEnabled())return;
                    ++inputs;lastInput=now;edit->setFocus();edit->selectAll();edit->setText(file);return;
                }
                if(now-lastInput<100)return;
                auto *buttons=f->findChild<QDialogButtonBox*>();if(!buttons)return;QAbstractButton *accept=nullptr;
                for(auto *button:buttons->buttons())if(buttons->buttonRole(button)==QDialogButtonBox::AcceptRole&&button->isEnabled()){if(accept){fail("ambiguous actual save button");return;}accept=button;}
                if(!accept)return;submitted=true;lastSubmit=now;++accepts;
                QPointer<QFileDialog> guardedDialog(f);QPointer<QAbstractButton> guardedButton(accept);
                QTimer::singleShot(0,f,[&,guardedDialog,guardedButton]{if(!guardedDialog||!guardedButton||stage!=2||chooser!=guardedDialog||!guardedButton->isEnabled()||!exactSave(guardedDialog)){submitted=false;return;}guardedButton->click();});
                return;
            }
            if(acted==d)return;acted=d;
            if(stage==0&&d->windowTitle()==QStringLiteral("重置影响草稿 · 只读")){step(1,"independent backup rehearsal");click(byText(d,QStringLiteral("创建并独立校验私有备份预演")));return;}
            if(stage==1&&d->findChild<QTableWidget*>("resetRehearsalRows")){step(2,"select new durable backup");click(byText(d,QStringLiteral("持久化新备份")));return;}
            if(stage==3&&d->objectName()=="durableBackupExportConsent"){
                auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::No)||!m->text().contains(file)||QFileInfo::exists(file)){fail("actual explicit new backup consent mismatch");return;}
                step(4,"explicit durable backup consent");click(m->button(QMessageBox::Yes));return;
            }
            if(stage==4&&d->objectName()=="durableBackupExportReceipt"){
                auto *m=qobject_cast<QMessageBox*>(d);if(!m||!m->text().contains(QStringLiteral("已原子发布"))||!m->text().contains(file)||!QFileInfo(file).isFile()){fail("actual durable backup receipt missing");return;}
                step(5,"existing verified backup readback entry");click(byText(d,QStringLiteral("登记既有外部重置结果复核")));return;
            }
            if(stage==5&&d->objectName()=="resetReadbackConsent"){
                auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::Cancel)){fail("actual readback consent default mismatch");return;}
                step(6,"explicit readback preparation consent");click(m->button(QMessageBox::Yes));return;
            }
            if(stage==6&&d->objectName()=="resetReadbackPrepared"){
                if(read(".git/refs/heads/main")!=oldHead||read(".git/index")!=oldIndex||read("focus.txt")!=oldLive){fail("source changed before external fixture action");return;}
                QFile f(file);if(!f.open(QIODevice::ReadOnly)){fail("actual durable archive missing");return;}archiveBytes=f.readAll();if(!archiveBytes.startsWith("GDBA")){fail("actual durable archive invalid");return;}f.close();
                auto *go=d->findChild<QPushButton*>("resetReadbackRead");if(!go||!go->isEnabled()){fail("actual explicit external readback action missing");return;}
                // External destructive action is confined to this generated
                // fixture. The actual application only verifies its result.
                if(!git({"reset","--hard",target})||(mismatch&&!write("focus.txt","late mismatch\n"))){fail("external fixture change failed");return;}
                afterHead=read(".git/refs/heads/main");afterIndex=read(".git/index");afterLive=read("focus.txt");
                if(afterHead.trimmed()!=target.toUtf8()){fail("external fixture reset did not reach selected actual target");return;}
                step(7,"external fixture reset observed, explicit readback");click(go);return;
            }
            if(stage==7&&d->objectName()=="resetReadbackResult"){
                auto *status=d->findChild<QLabel*>("resetReadbackStatus");auto *rows=d->findChild<QTableWidget*>("resetReadbackRows");
                if(!status||!rows||(mismatch?(!status->text().contains(QStringLiteral("未知"))||rows->rowCount()!=0):(!status->text().contains(QStringLiteral("全部匹配"))||rows->rowCount()!=1))){fail("actual external readback result differs from expected scope");return;}
                step(8,"actual result verified");if(!postModal(d,"accept"))fail("cannot close verified report");return;
            }
            fail("unexpected external reset fixture dialog");
        });elapsed.start();timer.start();watchdog.start(52000);QVERIFY(postModal(w.resetRisk_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(stage==8&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,stage)),60000);timer.stop();watchdog.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(!archiveBytes.isEmpty());
        QCOMPARE(read(".git/refs/heads/main"),afterHead);QCOMPARE(read(".git/index"),afterIndex);QCOMPARE(read("focus.txt"),afterLive);
        QFile archive(file);QVERIFY(archive.open(QIODevice::ReadOnly));QCOMPARE(archive.readAll(),archiveBytes);
    }
#endif
    void pinnedFlow07ExternalResetAndIndependentRestore_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow07ExternalResetAndIndependentRestore(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict independent native reset readback and recovery requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);root_+=QStringLiteral("-flow07");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));
        const auto source=root_;auto absolute=[&](const QString &n){return QDir(source).filePath(n);};
        auto native=[&](const QString &dir,const QStringList &args,QByteArray *out=nullptr){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(dir);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit||p.exitCode()!=0)return false;if(out)*out=p.readAllStandardOutput();return true;};
        auto gitBytes=[&](const QString &dir,const QStringList &args){QByteArray data;return native(dir,args,&data)?data:QByteArray{};};auto oid=[&](const QString &dir,const QString &n){return QString::fromLatin1(gitBytes(dir,{"rev-parse",n}).trimmed());};
        auto readAt=[](const QString &base,const QString &name){QFile f(QDir(base).filePath(name));return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        using FileSeal=QPair<quint32,QByteArray>;using Files=QMap<QString,FileSeal>;
        auto seal=[&](const QString &base,bool all=true){Files out;QDirIterator it(base,QDir::Files|QDir::Hidden|QDir::System,all?QDirIterator::Subdirectories:QDirIterator::NoIteratorFlags);while(it.hasNext()){const auto p=it.next();struct stat st{};QFile f(p);if(::lstat(QFile::encodeName(p).constData(),&st)!=0||!S_ISREG(st.st_mode)||!f.open(QIODevice::ReadOnly)){out.clear();return out;}out.insert(QDir(base).relativeFilePath(p),qMakePair(quint32(st.st_mode&0777),f.readAll()));}return out;};
        auto put=[&](const QString &name,const QByteArray &data,mode_t mode){return write(name,data)&&::chmod(QFile::encodeName(absolute(name)).constData(),mode)==0;};
        QVERIFY(native(source,{"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(native(source,{"config","core.ignorecase","false"}));QVERIFY(native(source,{"config","core.filemode","true"}));QVERIFY(native(source,{"config","core.autocrlf","false"}));
        QVERIFY(put("staged.txt","target staged\n",0644));QVERIFY(put("live.txt","target live\n",0644));QVERIFY(put("collision.txt","target collision\n",0644));QVERIFY(put("late.txt","target late\n",0644));QVERIFY(put("script.sh","target executable\n",0755));QVERIFY(native(source,{"add","."}));QVERIFY(native(source,{"commit","-qm","target"}));const auto target=oid(source,"HEAD");const auto targetIndex=gitBytes(source,{"ls-files","--stage","-z"});
        QVERIFY(native(source,{"rm","collision.txt","late.txt"}));QVERIFY(put("staged.txt","old HEAD staged\n",0644));QVERIFY(put("live.txt","old HEAD live\n",0644));QVERIFY(put("script.sh","old HEAD script\n",0644));QVERIFY(put("removed.txt","old-only tracked\n",0644));QVERIFY(native(source,{"add","."}));QVERIFY(native(source,{"commit","-qm","old head"}));const auto head=oid(source,"HEAD");QVERIFY(head!=target&&!head.isEmpty()&&!targetIndex.isEmpty());
        QVERIFY(put("staged.txt","staged only\n",0644));QVERIFY(put("script.sh","staged executable\n",0755));QVERIFY(native(source,{"add","staged.txt","script.sh"}));QVERIFY(put("live.txt","unstaged only\n",0640));QVERIFY(put("script.sh","unstaged executable\n",0740));QVERIFY(put("collision.txt","untracked colliding bytes\n",0600));QVERIFY(put("loose.txt","unrelated untracked stays\n",0640));
        const auto rawIndex=read(".git/index"),logicalIndex=gitBytes(source,{"ls-files","--stage","-z"});QVERIFY(!rawIndex.isEmpty()&&!logicalIndex.isEmpty());const auto rawDigest=QString::fromLatin1(QCryptographicHash::hash(rawIndex,QCryptographicHash::Sha256).toHex());
        QTemporaryDir external;QVERIFY(external.isValid());const auto parent=QFileInfo(external.path()).canonicalFilePath();const auto stalePath=QDir(parent).filePath("before-stale.gda"),archive=QDir(parent).filePath("before-confirmed.gda"),restored=QDir(parent).filePath("restored");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=source;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);const auto tree=w.repo_.tree_id(),repoId=w.repo_.repo_id();QCOMPARE(w.repo_.head_oid(),head.toStdString());QCOMPARE(w.repo_.head_ref(),std::string("refs/heads/main"));w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==target,30000);
        bool allOk=true;auto byText=[](QDialog *d,const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name)return b;return static_cast<QPushButton*>(nullptr);};
        auto capture=[&](QWidget *d,const QString &name){if(!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE")&&(d->width()<480||d->height()<260)){d->setMinimumSize(qMax(d->width(),640),qMax(d->height(),300));d->resize(d->minimumSize());}return captureCommonFixture(d,name);};
        auto run=[&](QObject *entry,int &phase,int done,const QString &name,auto handler){QString problem;QElapsedTimer deadline;deadline.start();QTimer timer,watchdog;timer.setInterval(15);watchdog.setSingleShot(true);
            auto fail=[&](const QString &why){if(problem.isEmpty()){problem=name+": "+why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<problem;}allOk=false;unwindFixtureModals();};
            auto click=[&](QAbstractButton *b){if(!b||!b->isEnabled()||!postModal(b,"click"))fail("actual control absent or disabled");};auto step=[&](int next,const char *action){qInfo().noquote()<<"FLOW07"<<name<<phase<<action;phase=next;};QPointer<QDialog> acted;
            connect(&watchdog,&QTimer::timeout,&w,[&]{fail("independent modal watchdog");});
            connect(&timer,&QTimer::timeout,&w,[&]{if(problem.isEmpty()&&deadline.elapsed()>110000)fail("modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;if(qobject_cast<QFileDialog*>(d)){handler(d,fail,click,step);return;}if(acted==d)return;acted=d;handler(d,fail,click,step);});
            timer.start();watchdog.start(120000);QVERIFY(postModal(entry,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==done&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),130000);timer.stop();watchdog.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(allOk);};
        QByteArray staleArchive,archived;Files confirmed,afterReset;auto auditFailed=[&]{for(const auto &r:w.core_.taskAudit().records())if(r.action==Request::kResetReadbackPrepare&&r.state==TaskAudit::Failed&&r.error==STALE_CONTEXT)return true;return false;};
        // Two real independent durable archives. A new covered path invalidates
        // the first before any source reset; the second is freshly verified.
        for(bool stale:{true,false}){
            const auto destination=stale?stalePath:archive;const auto frozen=seal(source);QVERIFY(!frozen.isEmpty());int phase=0;QPointer<QFileDialog> save;QElapsedTimer saveWait;bool queued=false;
            run(w.resetRisk_,phase,stale?6:8,stale?"stale old backup":"fresh verified external result",[&](QDialog*d,auto fail,auto click,auto step){
                if(phase==0&&d->windowTitle()==QStringLiteral("重置影响草稿 · 只读")){auto *rows=d->findChild<QListWidget*>("resetRiskPaths");auto *hard=d->findChild<QRadioButton*>("resetHardMode");auto *blocked=d->findChild<QPushButton*>("resetRiskWriteBlocked");auto *effect=d->findChild<QLabel*>("resetModeEffects");if(!rows||rows->count()!=6||!hard||!blocked||blocked->isEnabled()||!effect){fail("actual reset risk scope");return;}hard->setChecked(true);if(!effect->text().contains(QStringLiteral("实时保护范围未核对"))){fail("actual hard risk not disclosed");return;}if(!stale&&!capture(d,"GD-043-actual-hard-reset-risk")){fail("hard risk capture");return;}step(1,"independent backup review");click(byText(d,QStringLiteral("创建并独立校验私有备份预演")));return;}
                if(phase==1&&d->windowTitle()==QStringLiteral("私有备份独立核验")){auto *rows=d->findChild<QTableWidget*>("resetRehearsalRows");if(!rows||rows->columnCount()!=5||rows->rowCount()!=7||seal(source)!=frozen){fail("actual backup manifest paths");return;}int collision=-1,staged=-1,live=-1;for(int n=0;n<rows->rowCount();++n){if(!rows->item(n,0)){fail("missing affected path");return;}const auto name=rows->item(n,0)->text();if(name=="collision.txt")collision=n;if(name=="staged.txt")staged=n;if(name=="live.txt")live=n;}if(collision<0||staged<0||live<0||!rows->item(collision,1)->text().isEmpty()||rows->item(collision,2)->text()!=QString::fromLatin1(QCryptographicHash::hash(read("collision.txt"),QCryptographicHash::Sha256).toHex())||rows->item(staged,1)->text().isEmpty()||rows->item(live,2)->text().isEmpty()){fail("actual layer proof mismatch");return;}if(!stale&&!capture(d,"GD-210-actual-three-layer-backup-scope")){fail("backup scope capture");return;}step(2,"select new durable archive");click(byText(d,QStringLiteral("持久化新备份")));return;}
                if(phase==2){auto *f=qobject_cast<QFileDialog*>(d);if(!f||f->acceptMode()!=QFileDialog::AcceptSave||QFileInfo::exists(destination)){fail("actual new file chooser scope");return;}if(save!=f){save=f;saveWait.start();queued=false;f->setDirectory(parent);f->selectFile(QFileInfo(destination).fileName());connect(f,&QDialog::accepted,&w,[&,f,fail,step]{if(f->selectedFiles()!=QStringList{destination}||QFileInfo::exists(destination)){fail("save chooser accepted incorrect or existing path");return;}step(3,"actual fresh filename accepted");});return;}if(saveWait.elapsed()>10000){fail("save chooser watchdog");return;}if(queued)return;if(f->selectedFiles()!=QStringList{destination})return;auto *buttons=f->findChild<QDialogButtonBox*>();if(!buttons)return;for(auto *b:buttons->buttons())if(buttons->buttonRole(b)==QDialogButtonBox::AcceptRole&&b->isEnabled()){queued=true;click(b);return;}return;}
                if(phase==3&&d->objectName()=="durableBackupExportConsent"){auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::No)||!m->text().contains(destination)||QFileInfo::exists(destination)||seal(source)!=frozen){fail("actual new backup consent");return;}step(4,"explicit durable export");click(m->button(QMessageBox::Yes));return;}
                if(phase==4&&d->objectName()=="durableBackupExportReceipt"){auto *m=qobject_cast<QMessageBox*>(d);if(!m||!m->text().contains(QStringLiteral("已原子发布"))||!m->text().contains(rawDigest)||!m->text().contains(destination)||seal(source)!=frozen){fail("actual durable archive readback");return;}auto saved=readAt(parent,QFileInfo(destination).fileName());if(!saved.startsWith("GDBA")){fail("durable archive bytes absent");return;}
                    if(stale){staleArchive=saved;if(!put("late.txt","added after archive; would be covered\n",0600)){fail("fixture late actor");return;}confirmed=seal(source);if(confirmed==frozen){fail("fixture late path not added");return;}}
                    else{archived=saved;if(confirmed!=frozen||!capture(d,"GD-211-actual-durable-backup-readback")){fail("durable proof capture");return;}}
                    step(5,"explicit readback preparation");click(byText(d,QStringLiteral("登记既有外部重置结果复核")));return;}
                if(phase==5&&d->objectName()=="resetReadbackConsent"){auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::Cancel)||!m->text().contains(destination)){fail("actual observation consent");return;}step(6,"submit exact read-only preflight");click(m->button(QMessageBox::Yes));return;}
                if(!stale&&phase==6&&d->objectName()=="resetReadbackPrepared"){auto *m=qobject_cast<QMessageBox*>(d);auto *readAction=d->findChild<QPushButton*>("resetReadbackRead");if(!m||!readAction||m->defaultButton()!=m->button(QMessageBox::Cancel)||!m->text().contains(head)||!m->text().contains(target)||seal(source)!=confirmed||readAt(parent,"before-confirmed.gda")!=archived||gitBytes(source,{"symbolic-ref","HEAD"})!="refs/heads/main\n"||oid(source,"HEAD")!=head){fail("actual pre-reset exact scope");return;}
                    // Only independent disposable fixture actor performs hard reset.
                    if(!native(source,{"reset","--hard",target})||oid(source,"HEAD")!=target||gitBytes(source,{"ls-files","--stage","-z"})!=targetIndex||read("collision.txt")!="target collision\n"||read("late.txt")!="target late\n"||read("loose.txt")!="unrelated untracked stays\n"||QFileInfo::exists(absolute("removed.txt"))){fail("external fixture reset did not match target");return;}afterReset=seal(source);step(7,"observe independent hard reset");click(readAction);return;}
                if(!stale&&phase==7&&d->objectName()=="resetReadbackResult"){auto *status=d->findChild<QLabel*>("resetReadbackStatus");auto *rows=d->findChild<QTableWidget*>("resetReadbackRows");auto *buttons=d->findChild<QDialogButtonBox*>();if(!status||!rows||!buttons||rows->rowCount()!=7||!status->text().contains(QStringLiteral("全部匹配"))||!status->text().contains(QStringLiteral("GitDock 未执行真实重置"))||seal(source)!=afterReset||readAt(parent,"before-confirmed.gda")!=archived){fail("actual verified reset transition");return;}if(!capture(d,"GD-212-actual-external-reset-readback")){fail("actual reset readback capture");return;}step(8,"close actual result");click(buttons->button(QDialogButtonBox::Close));return;}
                fail("unexpected actual backup/reset modal");
            });QVERIFY(allOk&&phase==(stale?6:8));
            if(stale){QTRY_VERIFY_WITH_TIMEOUT(auditFailed(),30000);QCOMPARE(oid(source,"HEAD"),head);QVERIFY(seal(source)==confirmed);QCOMPARE(readAt(parent,"before-stale.gda"),staleArchive);QVERIFY(!QFileInfo::exists(archive));}
        }
        QVERIFY(!afterReset.isEmpty()&&!archived.isEmpty());QCOMPARE(readAt(parent,"before-stale.gda"),staleArchive);
        // Fresh explicit source Open; old plan is not reused for restoration.
        w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_&&w.repo_.head_oid()==target.toStdString(),30000);QCOMPARE(w.repo_.tree_id(),tree);
        int phase=0;FixtureFileChooser fileChooser,folderChooser;auto *inspect=w.findChild<QPushButton*>("backupInspectButton");QVERIFY(inspect&&inspect->isEnabled());
        run(inspect,phase,8,"independent new directory restore",[&](QDialog*d,auto fail,auto click,auto step){
            if(phase==0){auto *f=qobject_cast<QFileDialog*>(d);if(f){if(!fileChooser.drive(f,archive,false,&w,[step]{step(1,"exact durable archive selected");},[fail]{fail("wrong archive");}))fail("archive chooser failed");return;}}
            if(phase==1&&d->objectName()=="durableBackupReadConsent"){auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::No)||!m->text().contains(archive)){fail("actual selected archive consent");return;}step(2,"explicit archive read");click(m->button(QMessageBox::Yes));return;}
            if(phase==2&&d->windowTitle()==QStringLiteral("本地备份内容核验 · 只读")){QString text;for(auto *l:d->findChildren<QLabel*>())text+=l->text();if(!text.contains(format)||!text.contains(QStringLiteral("包含原始索引字节"))||seal(source)!=afterReset){fail("actual archive inspection");return;}step(3,"new independent target");click(byText(d,QStringLiteral("恢复到全新独立仓库（先复核）")));return;}
            if(phase==3){auto *f=qobject_cast<QFileDialog*>(d);if(f){if(!folderChooser.drive(f,parent,true,&w,[step]{step(4,"exact target parent selected");},[fail]{fail("wrong target parent");}))fail("target parent chooser failed");return;}}
            if(phase==4&&d->windowTitle()==QStringLiteral("新目录名称")){auto *input=qobject_cast<QInputDialog*>(d);if(!input){fail("target leaf input absent");return;}input->setTextValue("restored");step(5,"actual new target leaf");if(!postModal(input,"accept"))fail("cannot queue leaf");return;}
            if(phase==5&&d->windowTitle()==QStringLiteral("恢复分支草稿")){auto *input=qobject_cast<QInputDialog*>(d);if(!input){fail("branch input absent");return;}input->setTextValue("recovered");step(6,"actual new recovery branch");if(!postModal(input,"accept"))fail("cannot queue branch");return;}
            if(phase==6&&d->windowTitle()==QStringLiteral("确认创建全新独立恢复仓库")){auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::No)||!m->text().contains(restored)||!m->text().contains("recovered")||!m->text().contains(head)||!m->text().contains(rawDigest)||QFileInfo::exists(restored)||seal(source)!=afterReset||readAt(parent,"before-confirmed.gda")!=archived){fail("actual fresh restoration review");return;}if(!capture(d,"GD-213-actual-new-directory-confirmation")){fail("actual restore review capture");return;}step(7,"explicit new directory publication");click(m->button(QMessageBox::Yes));return;}
            if(phase==7&&d->windowTitle()==QStringLiteral("新目录恢复结果")){auto *m=qobject_cast<QMessageBox*>(d);Files expected;for(auto it=confirmed.cbegin();it!=confirmed.cend();++it)if(!it.key().contains('/'))expected.insert(it.key(),it.value());if(!m||!m->text().contains(QStringLiteral("已不可覆盖发布并逐文件回读"))||!m->text().contains(head)||!m->text().contains(rawDigest)||oid(restored,"HEAD")!=head||gitBytes(restored,{"symbolic-ref","HEAD"})!="refs/heads/recovered\n"||oid(restored,"refs/heads/main")!=head||gitBytes(restored,{"ls-files","--stage","-z"})!=logicalIndex||readAt(restored,".git/raw-index-archive")!=rawIndex||seal(restored,false)!=expected||seal(source)!=afterReset||readAt(parent,"before-confirmed.gda")!=archived){fail("actual independent directory layer mismatch");return;}if(!capture(d,"GD-214-actual-new-directory-verified-layers")){fail("actual restore result capture");return;}step(8,"close actual verified result");click(m->button(QMessageBox::Close));return;}
            fail("unexpected independent restore UI modal");
        });QVERIFY(allOk&&phase==8);const auto restoredSeal=seal(restored);QVERIFY(!restoredSeal.isEmpty());
        // Each actual standalone context lists exactly its own current worktree.
        auto worktree=[&](const QString &path,const QString &expectedHead,const QString &branch,const QString &name){int p=0;run(w.worktreeList_,p,1,name,[&](QDialog*d,auto fail,auto click,auto step){auto *rows=d->findChild<QTableWidget*>();auto *buttons=d->findChild<QDialogButtonBox*>();if(d->windowTitle()!=QStringLiteral("本地关联工作树（只读）")||!rows||!buttons||rows->rowCount()!=1||!rows->item(0,0)||!rows->item(0,1)||!rows->item(0,2)||rows->item(0,0)->text()!=path||!rows->item(0,1)->text().contains(branch)||!rows->item(0,1)->text().contains(QStringLiteral("当前路径"))||rows->item(0,2)->toolTip()!=expectedHead){fail("actual separate worktree identity");return;}if(!capture(d,name)){fail("worktree capture");return;}step(1,"close real worktree list");click(buttons->button(QDialogButtonBox::Close));});QVERIFY(allOk&&p==1);};
        worktree(source,target,"refs/heads/main","GD-052-actual-original-reset-context");w.openTrusted(restored);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_&&w.repo_.head_oid()==head.toStdString(),30000);QVERIFY(w.repo_.tree_id()!=tree&&w.repo_.repo_id()!=repoId);QCOMPARE(w.repo_.head_ref(),std::string("refs/heads/recovered"));worktree(restored,head,"refs/heads/recovered","GD-052-actual-independent-recovered-context");
        QVERIFY(seal(source)==afterReset&&seal(restored)==restoredSeal);QCOMPARE(readAt(parent,"before-stale.gda"),staleArchive);QCOMPARE(readAt(parent,"before-confirmed.gda"),archived);
#endif
    }
    void privateResetRehearsalRealBackupAndRestorationDialogs(){
        QVERIFY(git({"commit","-qam","second"}));QVERIFY(write("focus.txt","staged\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","live\n"));QVERIFY(write("loose","untracked\n",true));
        const auto head=read(".git/refs/heads/main"),index=read(".git/index");MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.pages_->setCurrentWidget(w.historyPage_);w.history_->selectRow(1);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        int stage=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("重置影响草稿 · 只读")){++stage;click("创建并独立校验私有备份预演");return;}
            if(stage==1&&d->windowTitle()==QStringLiteral("私有备份独立核验")){auto *t=d->findChild<QTableWidget*>("resetRehearsalRows");if(t&&t->rowCount()==2){++stage;click("确认在私有副本硬重置并再次恢复");}return;}
            if(stage==2&&d->windowTitle()==QStringLiteral("私有重置与再次恢复核对")){auto *t=d->findChild<QTableWidget*>("resetRehearsalRows");if(t&&t->rowCount()==2){++stage;d->reject();}}
        });timer.start();w.resetRisk_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==3&&!w.active_,60000);timer.stop();QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),QByteArray("live\n"));QCOMPARE(read("loose"),QByteArray("untracked\n"));
    }
#endif
    void branchComparisonOpensPrivateConflictPreview(){
        QVERIFY(write("focus.txt","common base\n"));QVERIFY(git({"add","--","focus.txt"}));QVERIFY(git({"commit","-qm","merge base"}));
        QVERIFY(git({"branch","right"}));QVERIFY(git({"switch","-c","left"}));QVERIFY(write("focus.txt","left change\n"));
        QVERIFY(git({"commit","-qam","left"}));QVERIFY(git({"switch","right"}));QVERIFY(write("focus.txt","right change\n"));QVERIFY(git({"commit","-qam","right"}));
        QVERIFY(git({"switch","left"}));QVERIFY(write("focus.txt","dirty live\n"));
        const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        int stage=0;bool conflict=false,threeSides=false,actualDiff3=false,externalBlocked=false,biasVerified=false,draftObserved=false,captured=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *buttons=dialog->findChild<QDialogButtonBox*>();if(!buttons){dialog->reject();return;}
            auto click=[&](const QString &name){for(auto *button:buttons->buttons())if(button->text()==name&&button->isEnabled()){button->click();return true;}return false;};
            if(stage==0){
                auto combos=dialog->findChildren<QComboBox*>();if(combos.size()!=2){dialog->reject();return;}
                for(auto *combo:combos){const auto branch=combo->accessibleName()=="左侧分支"?QString("refs/heads/left"):QString("refs/heads/right");
                    for(int i=0;i<combo->count();++i)if(combo->itemText(i).contains(branch)){combo->setCurrentIndex(i);break;}}
                ++stage;click("开始比较");return;
            }
            if(stage==1){++stage;click("合并预览（右到左）");return;}
            if(stage==2){auto *table=dialog->findChild<QTableWidget*>();conflict=table&&table->rowCount()==1&&table->columnCount()==2&&
                table->item(0,0)->text()=="focus.txt"&&table->item(0,1)->text()=="冲突";++stage;if(conflict){table->selectRow(0);click("查看冲突三方");return;}}
            if(stage==3){auto *table=dialog->findChild<QTableWidget*>();threeSides=table&&table->rowCount()==1&&table->columnCount()==4&&
                table->item(0,1)->text()=="common base"&&table->item(0,2)->text()=="left change"&&table->item(0,3)->text()=="right change";
                auto *draft=dialog->findChild<QTextEdit*>("conflictTextDraft");auto *left=dialog->findChild<QPushButton*>("conflictDraftLeft");auto *right=dialog->findChild<QPushButton*>("conflictDraftRight");auto *reset=dialog->findChild<QPushButton*>("conflictDraftReset");auto *mark=dialog->findChild<QPushButton*>("conflictResolveBlocked");
                if(draft&&left&&right&&reset&&mark&&!draft->isReadOnly()&&!mark->isEnabled()){left->click();draftObserved=draft->toPlainText()=="left change";right->click();draftObserved&=draft->toPlainText()=="right change";reset->click();draftObserved&=draft->toPlainText().isEmpty();draft->setPlainText("manual temporary resolution");if(draftObserved)captured=captureCommonFixture(dialog,"GD-005");}
                QTimer policy;policy.setInterval(5);connect(&policy,&QTimer::timeout,&window,[&]{auto *p=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(p&&p->windowTitle()==QStringLiteral("外部合并工具")){for(auto *b:p->findChildren<QPushButton*>())if(b->text()==QStringLiteral("启动外部工具（未授权）"))externalBlocked=!b->isEnabled();p->reject();}});policy.start();click("外部合并工具");policy.stop();++stage;click("查看复用候选（只读）");return;}
            if(stage==4){auto *text=dialog->findChild<QTextEdit*>();actualDiff3=text&&text->toPlainText().contains("TARGET")&&text->toPlainText().contains("left change")&&text->toPlainText().contains("right change");++stage;click("返回三方源文件");return;}
            if(stage==5){++stage;click("冲突偏向来源右侧");return;}
            if(stage==6){auto *text=dialog->findChild<QTextEdit*>();biasVerified=text&&text->toPlainText()=="right change";++stage;}
            dialog->reject();
        });
        timer.start();window.branchCompare_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&conflict&&threeSides&&actualDiff3&&externalBlocked&&biasVerified&&draftObserved&&captured,30000);timer.stop();
        QCOMPARE(stage,7);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("dirty live\n"));
    }

    void patchMailDamagedBodyShowsActualPartialAndNoOutput(){
        const QByteArray header="From: Fixture Author <fixture@example.invalid>\nSubject: [PATCH] damaged fixture\nMIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: base64\n\n";
        const QByteArray body="Actual recoverable explanation\n\n---\ndiff --git a/focus.txt b/focus.txt\n--- a/focus.txt\n+++ b/focus.txt\n@@ -1 +1 @@\n-head\n+changed\n";
        auto encoded=body.toBase64();encoded.chop(3);const auto raw=header+encoded+"\n";const auto path=temp_.filePath(QString("GD091 damaged %1.eml").arg(fixture_));QFile input(path);QVERIFY(input.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(input.write(raw),qint64(raw.size()));input.close();
        const auto before=read(".git/index"),live=read("focus.txt"),head=read(".git/refs/heads/main");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        gitdock::v1::PatchInputResult observed;QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_patch_input())observed=r.patch_input();});connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        int phase=0;QString problem;QElapsedTimer deadline;deadline.start();FixtureFileChooser chooser;QTimer timer;timer.setInterval(10);
        auto fail=[&](const QString &why){if(problem.isEmpty())problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>25000)fail("damaged mail fixture watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){for(auto *button:d->findChildren<QPushButton*>())if(button->text()==QStringLiteral("解析单封邮件")&&button->isEnabled()){phase=1;if(!postModal(button,"click"))fail("could not queue real native parse");return;}fail("actual parse entry missing");return;}
            if(phase==1){if(auto *f=qobject_cast<QFileDialog*>(d)){if(!chooser.drive(f,path,false,&w,[&]{phase=2;},[&]{fail("damaged mail file selection changed");}))fail("real damaged mail chooser failed");}return;}
            if(phase==2&&d->windowTitle()==QStringLiteral("补丁 / 邮件只读预览")){
                auto *status=d->findChild<QLabel*>("patchMailParseStatus");auto *recognized=d->findChild<QLabel*>("patchMailParseRecognized");auto *rows=d->findChild<QTableWidget*>("patchMailParseRows");auto *preview=d->findChild<QPlainTextEdit*>("patchMailParsePartialPreview");auto *save=d->findChild<QPushButton*>("patchMailParseSave");
                const auto &m=observed.mail_parse();const auto digest=QString::fromLatin1(QCryptographicHash::hash(raw,QCryptographicHash::Sha256).toHex());
                if(!observed.has_mail_parse()||observed.status()!="parsed_partial"||!m.partial()||!m.native_exit_known()||m.native_exit_code()!=0||m.reason()!=gitdock::v1::MAIL_PARSE_REASON_BASE64_MALFORMED||m.transfer_check()!=gitdock::v1::MAIL_TRANSFER_CHECK_TOP_LEVEL_BASE64||m.range_start()!=quint64(raw.size()-2)||m.range_end_exclusive()!=quint64(raw.size()-1)||QString::fromStdString(observed.input_digest())!=digest||!m.message_present()||!m.patch_present()||observed.files_size()!=2||observed.files(0).status()!="partial_unverified"||observed.files(1).status()!="partial_unverified"||observed.files(0).data().find("Actual recoverable explanation")==std::string::npos){fail("actual native partial result/range mismatch");return;}
                if(!status||!status->text().contains(QStringLiteral("Base64"))||!status->text().contains(QStringLiteral("退出码 0"))||!status->text().contains(QString("[%1, %2)").arg(raw.size()-2).arg(raw.size()-1))||!recognized||!recognized->text().contains("Fixture Author")||!recognized->text().contains("damaged fixture")||!rows||rows->rowCount()!=2||!rows->item(0,0)||!rows->item(1,0)||rows->item(0,0)->text()!="message.txt"||rows->item(1,0)->text()!="patch.diff"||!preview||!preview->isReadOnly()||!preview->toPlainText().contains("Actual recoverable explanation")||!save||save->isEnabled()){fail("actual partial fields or output refusal mismatch");return;}
                if(!captureCommonFixture(d,"GD-091-partial-malformed-body")){fail("actual partial mail source capture failed");return;}phase=3;if(!postModal(d,"reject"))fail("could not close partial result");return;
            }
            fail("unexpected damaged mail modal");
        });timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(phase,3);
        QFile preserved(path);QVERIFY(preserved.open(QIODevice::ReadOnly));QCOMPARE(preserved.readAll(),raw);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),live);QCOMPARE(read(".git/refs/heads/main"),head);
        bool audited=false;for(const auto &record:w.core_.taskAudit().records())if(record.action==gitdock::v1::Request::kPatchInput){QCOMPARE(record.state,int(TaskAudit::Failed));audited=true;}QVERIFY(audited);
    }

    void patchApplyFailedNativeHunkAndNewSelectionActualDialogs_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void patchApplyFailedNativeHunkAndNewSelectionActualDialogs(){
        using namespace gitdock::v1;QFETCH(QString,format);QStringList lines;for(int i=1;i<=20;++i)lines<<QString("line %1").arg(i);lines[11]="secret=fixture-private";
        auto body=[](const QStringList &v){return (v.join('\n')+'\n').toUtf8();};
        QVERIFY(write("spaced file.txt",body(lines),true));QVERIFY(git({"add","spaced file.txt"}));QVERIFY(git({"commit","-qm","base patch target"}));const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"switch","-qc","intended"}));QVERIFY(write("focus.txt","changed\nkeep\n"));auto edit=lines;edit[11]="expected patch";QVERIFY(write("spaced file.txt",body(edit)));QVERIFY(git({"commit","-qam","actual intended patch"}));
        const auto intended=QString::fromUtf8(read(".git/refs/heads/intended")).trimmed();QVERIFY(git({"switch","main"}));edit=lines;edit[11]="target differs";QVERIFY(write("spaced file.txt",body(edit)));QVERIFY(git({"commit","-qam","actual mismatch target"}));
        const auto target=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);
        env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("HOME",temp_.path());env.insert("LC_ALL","C");
        auto nativePatch=[&](const QStringList &paths)->QByteArray{
            QProcess p;p.setProcessEnvironment(env);p.setWorkingDirectory(root_);p.start(git_,QStringList{"--literal-pathspecs","diff-tree","-r","-p","--no-commit-id","--full-index",base,intended,"--"}+paths);
            if(!p.waitForFinished(15000)||p.exitCode()!=0)return {};return p.readAllStandardOutput();
        };
        const auto bad=nativePatch({"focus.txt","spaced file.txt"}),good=nativePatch({"focus.txt"});QVERIFY(!bad.isEmpty()&&!good.isEmpty()&&bad!=good&&bad.contains("secret=fixture-private"));
        // Actual native reference on this disposable selected target, before
        // introducing different live staging/worktree changes.
        QProcess native;native.setProcessEnvironment(env);native.setWorkingDirectory(root_);native.start(git_,{"apply","--check","--cached","--whitespace=nowarn","-"});QVERIFY(native.waitForStarted(10000));QCOMPARE(native.write(bad),qint64(bad.size()));native.closeWriteChannel();QVERIFY(native.waitForFinished(15000));QCOMPARE(native.exitCode(),1);
        const auto nativeErr=native.readAllStandardError();QVERIFY(nativeErr.contains("error: patch failed: spaced file.txt:9")&&nativeErr.contains("error: spaced file.txt: patch does not apply"));
        QVERIFY(write("focus.txt","local staged\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","local dirty\n"));
        const auto index=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt"),tip=read(".git/refs/heads/main"),space=read("spaced file.txt");
        const auto badPath=temp_.filePath(QString("failed-apply-%1.patch").arg(fixture_)),goodPath=temp_.filePath(QString("corrected-apply-%1.patch").arg(fixture_));
        for(const auto &v:{qMakePair(badPath,bad),qMakePair(goodPath,good)}){QFile f(v.first);QVERIFY(f.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(f.write(v.second),qint64(v.second.size()));f.close();}
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,typedBad=0,typedGood=0;QString problem;QPointer<QDialog> acted;FixtureFileChooser chooser;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const Response&r){if(r.has_patch_input()){
            const auto &v=r.patch_input();if(v.has_apply_check()&&v.apply_check().private_index_unchanged()&&v.oid()==target.toStdString()){
                if(!v.applicable()&&v.apply_check().native_exit_code()==1&&QByteArray::fromStdString(v.input_digest())==QCryptographicHash::hash(bad,QCryptographicHash::Sha256).toHex())++typedBad;
                if(v.applicable()&&v.apply_check().native_exit_code()==0&&QByteArray::fromStdString(v.input_digest())==QCryptographicHash::hash(good,QCryptographicHash::Sha256).toHex())++typedGood;
            }
        }});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>40000)problem="patch failed hunk watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==1||phase==3){if(auto *f=qobject_cast<QFileDialog*>(d)){
                if(!chooser.drive(f,phase==1?badPath:goodPath,false,&w,[&]{++phase;},[&]{problem="actual selected patch changed";unwindFixtureModals();}))fail("exact selected file acceptance timed out");return;}}
            if(acted==d)return;acted=d;
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){for(auto *b:d->findChildren<QPushButton*>())if(b->text()=="检查补丁是否可应用（私有索引）"){++phase;if(!postModal(b,"click"))fail("queue native check");return;}fail("actual check entry missing");return;}
            if(auto *t=d->findChild<QTableWidget*>("patchApplyRows")){
                auto *finding=d->findChild<QLabel*>("patchApplyFinding"),*fixed=d->findChild<QLabel*>("patchApplyFixedTarget"),*ev=d->findChild<QLabel*>("patchApplyNativeEvidence"),*hash=d->findChild<QLabel*>("patchInputFinding");
                auto *execute=d->findChild<QPushButton*>("patchApplyExecuteBlocked"),*again=d->findChild<QPushButton*>("patchApplyRecheck");
                if(!finding||!fixed||!ev||!hash||!execute||execute->isEnabled()||!again||!again->isEnabled()||!fixed->text().contains(target)||!ev->text().contains("逐字节回读不变")||t->columnCount()!=4){fail("actual fixed-target check evidence missing");return;}
                if(phase==2){
                    QString failed,unknown;for(int i=0;i<t->rowCount();++i){if(t->item(i,0)->text()=="spaced file.txt")failed=t->item(i,3)->text();if(t->item(i,0)->text()=="focus.txt")unknown=t->item(i,3)->text();}
                    if(t->rowCount()!=2||!finding->text().contains("整体检查未通过")||!failed.contains("上下文不匹配")||!failed.contains("起点：9")||!unknown.contains("未确认通过")||!ev->text().contains("退出码：1")||!hash->text().contains(QString::fromLatin1(QCryptographicHash::hash(bad,QCryptographicHash::Sha256).toHex()))){fail("native failure location or unlocated row mismatch");return;}
                    for(auto *l:d->findChildren<QLabel*>())if(l->text().contains("secret=fixture-private")){fail("unredacted diagnostic content exposed");return;}
                    if(format=="sha1"&&!captureCommonFixture(d,"GD-085")){fail("actual failure hunk capture");return;}++phase;if(!postModal(again,"click"))fail("queue fresh selected input recheck");return;
                }
                if(phase!=4||t->rowCount()!=1||t->item(0,0)->text()!="focus.txt"||t->item(0,3)->text()!="通过整体检查"||!ev->text().contains("退出码：0")||!hash->text().contains(QString::fromLatin1(QCryptographicHash::hash(good,QCryptographicHash::Sha256).toHex()))){fail("corrected actual patch check did not bind new bytes");return;}
                ++phase;d->reject();return;
            }
            fail("unexpected actual check modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==5&&!w.active_),qPrintable(fixtureModalState(w,phase)),45000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typedBad,1);QCOMPARE(typedGood,1);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("spaced file.txt"),space);
        for(const auto &v:{qMakePair(badPath,bad),qMakePair(goodPath,good)}){QFile f(v.first);QVERIFY(f.open(QIODevice::ReadOnly));QCOMPARE(f.readAll(),v.second);}
    }
    void patchMailApplyCheckRealDialog(){
        const auto path=temp_.filePath("apply-check.patch");QFile file(path);QVERIFY(file.open(QIODevice::WriteOnly|QIODevice::NewOnly));QVERIFY(file.write("diff --git a/focus.txt b/focus.txt\n--- a/focus.txt\n+++ b/focus.txt\n@@ -1,2 +1,2 @@\n-head\n+changed\n keep\n")>0);file.close();
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const auto index=read(".git/index"),working=read("focus.txt");bool selected=false,verified=false;int phase=0;QString problem;FixtureFileChooser chooser;QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="apply-check watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](const QString &why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("检查补丁是否可应用（私有索引）")&&b->isEnabled()){phase=1;if(!postModal(b,"click"))fail("cannot queue actual check button");return;}fail("missing apply-check button");return;}
            if(phase==1){if(auto *f=qobject_cast<QFileDialog*>(d)){
                if(!chooser.drive(f,path,false,&w,[&]{selected=true;phase=2;},[&]{problem="file selection changed at real acceptance";unwindFixtureModals();}))
                    fail("file selection mismatch or chooser acceptance timed out");
                return;}}
            if(phase==2&&d->windowTitle()==QStringLiteral("补丁 / 邮件只读预览")){
                auto *t=d->findChild<QTableWidget*>();verified=t&&t->rowCount()==1&&t->columnCount()==4&&t->item(0,0)&&t->item(0,3)&&t->item(0,0)->text()=="focus.txt"&&t->item(0,3)->text()==QStringLiteral("通过整体检查");
                if(!verified){fail("actual private index apply-check result mismatch");return;}phase=3;postModal(d,"reject");return;}
        });timer.start();postModal(w.patchMailTools_,"click");QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(selected&&verified);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),working);
    }
    void patchInputNoncomputableAndTrailerEmptyActualDialogs_data(){
        QTest::addColumn<QString>("format");QTest::addColumn<int>("which");
        for(const auto *fmt:{"sha1","sha256"})for(int i=0;i<4;++i){const auto tag=QByteArray(fmt)+"-"+QByteArray::number(i);QTest::newRow(tag.constData())<<QString::fromLatin1(fmt)<<i;}
    }
    void patchInputNoncomputableAndTrailerEmptyActualDialogs(){
        QFETCH(QString,format);QFETCH(int,which);
        const bool patch=which<2,positive=which==3;
        const auto path=temp_.filePath(QString("patch-boundary-%1.txt").arg(fixture_));
        const QByteArray input=which==0?QByteArray{}:which==1?QByteArray("diff --git a/f b/f\nindex 123..456 100644\n"):
            which==2?QByteArray("Subject: ordinary prose\n\nExplanation: another colon\ncontinues here.\n"):
            QByteArray("Subject: prose\n\nThis body: has a colon.\n\nFixes: one\nFixes: two\n continuation\n");
        const QByteArray expected=positive?QByteArray("Fixes: one\nFixes: two continuation\n"):QByteArray{};
        QFile file(path);QVERIFY(file.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(file.write(input),qint64(input.size()));QVERIFY(file.flush());file.close();
        const auto index=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),live=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const QString sentinel=QStringLiteral("clipboard fixture unchanged");QApplication::clipboard()->setText(sentinel);
        int phase=0,typed=0;QString problem;QPointer<QDialog> acted;FixtureFileChooser picker;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_patch_input()){
            const auto &v=r.patch_input();const auto status=patch?"not_computable":positive?"ready":"no_trailers";
            if(v.status()==status&&QByteArray::fromStdString(v.preview_text())==expected&&QByteArray::fromStdString(v.input_digest())==QCryptographicHash::hash(input,QCryptographicHash::Sha256).toHex()&&!v.applicable())++typed;
        }});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="patch/trailer boundary watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==1){if(auto *f=qobject_cast<QFileDialog*>(d)){
                if(!picker.drive(f,path,false,&w,[&]{phase=2;},[&]{problem="actual file selection changed";unwindFixtureModals();}))fail("exact selected file acceptance timed out");return;}}
            if(acted==d)return;acted=d;
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){
                const auto action=patch?QStringLiteral("计算补丁文件标识"):QStringLiteral("解析提交附加信息");
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==action&&b->isEnabled()){++phase;if(!postModal(b,"click"))fail("queue real patch/trailer action");return;}
                fail("selected patch/trailer action missing");return;
            }
            if(phase==2&&d->windowTitle()==QStringLiteral("补丁 / 邮件只读预览")){
                auto *finding=d->findChild<QLabel*>("patchInputFinding");auto *reason=d->findChild<QLabel*>(patch?"patchIdentityBoundary":"patchTrailerBoundary");
                auto *copy=d->findChild<QPushButton*>("patchPreviewCopy");auto *text=d->findChild<QTextEdit*>("patchPreviewText");
                const auto status=patch?QStringLiteral("不可计算：没有有效差异"):positive?QStringLiteral("预览完成"):QStringLiteral("未发现有效附加字段");
                if(!finding||!finding->text().contains(status)||!reason||!copy||!text||!text->isReadOnly()||text->toPlainText().toUtf8()!=expected||copy->isEnabled()!=positive){fail("actual boundary empty/result mismatch");return;}
                if(positive){copy->click();if(QApplication::clipboard()->text().toUtf8()!=expected){fail("all native parsed fields not copied");return;}}
                else if(QApplication::clipboard()->text()!=sentinel||!reason->text().contains(patch?QStringLiteral("不视为相同或匹配"):QStringLiteral("正文中的冒号不作为字段"))){fail("empty result falsely matched or copied");return;}
                if(format=="sha1"&&(which==1||which==2)&&!captureCommonFixture(d,patch?"GD-087":"GD-093")){fail("capture actual boundary dialog");return;}
                ++phase;d->reject();return;
            }
            fail("unexpected patch/trailer boundary modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typed,1);
        QVERIFY(file.open(QIODevice::ReadOnly));QCOMPARE(file.readAll(),input);file.close();QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("focus.txt"),live);
    }
#ifdef Q_OS_LINUX
    void patchRequestActualControlledReceiverMismatch_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void patchRequestActualControlledReceiverMismatch(){
        using namespace gitdock::v1;QFETCH(QString,format);
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("requires pinned installation for actual controlled receiver");
        OwnedRemotePlan plan;{
            CoreClient producer;Response last;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){last=r;});
            producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));QTRY_VERIFY_WITH_TIMEOUT(last.has_hello(),15000);
            Request prep;prep.set_request_id(2);prep.set_generation(2);prep.mutable_owned_remote_prepare()->set_object_format(format.toStdString());prep.mutable_owned_remote_prepare()->set_explicitly_create_owned(true);QVERIFY(producer.send(prep));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_plan(),150000);plan=last.owned_remote_plan();
            Request confirm;confirm.set_request_id(3);confirm.set_generation(2);auto *q=confirm.mutable_owned_remote_confirm();q->set_workspace_id(plan.workspace_id());q->set_plan_id(plan.plan_id());q->set_receipt_digest(plan.receipt_digest());q->set_challenge(plan.challenge());q->set_explicitly_confirmed(true);QVERIFY(producer.send(confirm));QTRY_VERIFY_WITH_TIMEOUT(last.has_owned_remote_status()&&last.owned_remote_status().completed(),150000);producer.closeSession();
        }
        const QString workspace=QString::fromStdString(plan.workspace_id());QVERIFY(QRegularExpression("^[A-Za-z0-9]{16}$").match(workspace).hasMatch());
        struct Cleanup{QString id;~Cleanup(){QDir d(QDir("/tmp").filePath("gitdock-owned-remote-"+id));if(d.exists("enrollment")&&!QFileInfo(d.path()).isSymLink())d.removeRecursively();}} cleanup{workspace};
        const auto receiver=QDir("/tmp").filePath("gitdock-owned-remote-"+workspace+"/receiver.git");
        const auto remoteTip=QString::fromStdString(plan.candidate_oid());auto bytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        const auto remoteRef=QDir(receiver).filePath("refs/heads/main");const auto remoteBefore=bytes(remoteRef);QCOMPARE(QString::fromUtf8(remoteBefore).trimmed(),remoteTip);
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(git({"commit","-qm","expected update"}));const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(tip!=remoteTip);
        QVERIFY(git({"remote","add","origin","file://"+receiver}));QVERIFY(git({"update-ref","refs/remotes/origin/main",tip}));
        const auto tracking=read(".git/refs/remotes/origin/main"),index=read(".git/index"),head=read(".git/HEAD"),config=read(".git/config"),work=read("focus.txt"),localRef=read(".git/refs/heads/main");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,typed=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const Response&r){if(r.has_patch_export()){
            const auto &v=r.patch_export();if(v.receiver_state()==PATCH_RECEIVER_MISMATCH&&v.receiver_main_oid()==remoteTip.toStdString()&&v.local_tracking_matches()&&v.observed_remote_oid()==tip.toStdString()&&v.query().explicitly_read_local_receiver())++typed;
        }});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>120000)problem="patch controlled receiver watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            auto named=[&](const QString &name)->QPushButton*{for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name)return b;return nullptr;};
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){auto *b=named("生成本地合入请求摘要");if(!b||!b->isEnabled()){fail("request summary entry");return;}++phase;if(!postModal(b,"click"))fail("queue summary");return;}
            if(phase==1&&d->windowTitle()==QStringLiteral("生成本地合入请求")){
                auto *a=d->findChild<QLineEdit*>("patchExportBase"),*b=d->findChild<QLineEdit*>("patchExportTip"),*ref=d->findChild<QLineEdit*>("patchRequestRemoteRef");auto *consent=d->findChild<QCheckBox*>("patchRequestLocalConsent");auto *go=named("生成本地摘要");
                if(!a||!b||!ref||!consent||consent->isEnabled()||consent->isChecked()||!go){fail("local receiver must require explicit selected consent");return;}
                a->setText(base);b->setText(tip);ref->setText("refs/remotes/origin/main");if(!consent->isEnabled()){fail("actual remote reference not selectable");return;}consent->setChecked(true);ref->setText("refs/remotes/other/main");if(consent->isChecked()){fail("changing selection retained prior consent");return;}ref->setText("refs/remotes/origin/main");consent->setChecked(true);++phase;if(!postModal(go,"click"))fail("queue locally consented read");return;
            }
            if(phase==2&&d->windowTitle()==QStringLiteral("本地合入请求草稿")){
                auto *status=d->findChild<QLabel*>("patchRequestReceiver"),*local=d->findChild<QLabel*>("patchRequestTracking");auto *send=d->findChild<QPushButton*>("patchRequestSendBlocked");auto *edit=d->findChild<QTextEdit*>("patchRequestSummary");
                if(!status||!local||!send||send->isEnabled()||!edit||edit->isReadOnly()||!status->text().contains("不一致")||!status->text().contains("不可直接发送")||!status->text().contains(remoteTip)||!local->text().contains("匹配（本地记录）")||!local->text().contains(tip)||!edit->toPlainText().contains("MISMATCH: observed "+remoteTip)||!edit->toPlainText().contains("not ready to send")||edit->toPlainText().contains("file://")){fail("actual receiver mismatch not shown separately from matching local tracking");return;}
                if(format=="sha1"&&!captureCommonFixture(d,"GD-088")){fail("capture actual receiver mismatch");return;}++phase;d->reject();return;
            }
            fail("unexpected local request modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!w.active_),qPrintable(fixtureModalState(w,phase)),125000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typed,1);QCOMPARE(read(".git/refs/remotes/origin/main"),tracking);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),localRef);QCOMPARE(bytes(remoteRef),remoteBefore);
    }
#endif
    void stripspaceEmptyRetainsDraftAndRuleReentryActualDialog_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void stripspaceEmptyRetainsDraftAndRuleReentryActualDialog(){
        QFETCH(QString,format);const auto index=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),live=read("focus.txt");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        const QString draft="existing original commit draft",input="# keep draft  \n\n# second",expected="# keep draft\n\n# second\n",sentinel="clipboard unchanged";
        w.commitMessageDraft_=draft;QApplication::clipboard()->setText(sentinel);int phase=0,typed=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_patch_input()){const auto &v=r.patch_input();if((v.status()=="empty_normalized"&&v.preview_text().empty())||(v.status()=="ready"&&v.preview_text()==expected.toStdString()))++typed;}});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="stripspace empty watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){for(auto *b:d->findChildren<QPushButton*>())if(b->text()=="规范提交说明"){++phase;if(!postModal(b,"click"))fail("queue stripspace");return;}fail("entry absent");return;}
            if(auto *edit=d->findChild<QTextEdit*>("patchStripInput")){
                auto *rules=d->findChild<QCheckBox*>("patchStripComments");auto *buttons=d->findChild<QDialogButtonBox*>();
                if(!rules||!buttons||!rules->isChecked()||(phase!=1&&phase!=3)){fail("rule selection or original missing");return;}
                if(phase==1){if(edit->toPlainText()!=draft){fail("actual initial draft lost");return;}edit->setPlainText(input);}
                else{if(edit->toPlainText()!=input){fail("actual original text not retained at reentry");return;}rules->setChecked(false);}
                ++phase;if(!postModal(buttons->button(QDialogButtonBox::Ok),"click"))fail("queue actual normalization");return;
            }
            if(auto *original=d->findChild<QTextEdit*>("patchStripOriginal")){
                auto *finding=d->findChild<QLabel*>("patchInputFinding"),*reason=d->findChild<QLabel*>("patchStripBoundary");auto *text=d->findChild<QTextEdit*>("patchPreviewText");auto *copy=d->findChild<QPushButton*>("patchPreviewCopy");auto *adjust=d->findChild<QPushButton*>("patchStripAdjust");
                if((phase!=2&&phase!=4)||!finding||!reason||!text||!copy||!adjust||!original->isReadOnly()||original->toPlainText()!=input||w.commitMessageDraft_!=draft){fail("actual original comparison lost");return;}
                if(phase==2){
                    if(!finding->text().contains("清理后为空")||!reason->text().contains("检查 Git 默认 # 注释过滤规则")||!reason->text().contains("不会用空说明覆盖原稿")||!text->toPlainText().isEmpty()||copy->isEnabled()||QApplication::clipboard()->text()!=sentinel){fail("empty result incorrectly usable");return;}
                    if(format=="sha1"&&!captureCommonFixture(d,"GD-094")){fail("actual empty normalization capture");return;}++phase;if(!postModal(adjust,"click"))fail("queue exact original reentry");return;
                }
                if(text->toPlainText()!=expected||!copy->isEnabled()){fail("actual rules-off result mismatch");return;}
                copy->click();if(QApplication::clipboard()->text()!=expected||w.commitMessageDraft_!=draft){fail("explicit copy changed draft or bytes");return;}++phase;d->reject();return;
            }
            fail("unexpected stripspace modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==5&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typed,2);QCOMPARE(w.commitMessageDraft_,draft);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("focus.txt"),live);
    }
    void mailSplitActualCollisionReselectAndProtectedOutput_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void mailSplitActualCollisionReselectAndProtectedOutput(){
        using namespace gitdock::v1;QFETCH(QString,format);
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(git({"commit","-qm","first mail"}));
        QVERIFY(write("new.txt","second mail fixture\n",true));QVERIFY(git({"add","new.txt"}));QVERIFY(git({"commit","-qm","second mail"}));
        const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();const auto index=read(".git/index"),head=read(".git/HEAD"),live=read("focus.txt"),localRef=read(".git/refs/heads/main");
        auto env=QProcessEnvironment::systemEnvironment();for(const auto &k:env.keys())if(k.startsWith("GIT_",Qt::CaseInsensitive))env.remove(k);
        env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("HOME",temp_.path());
        QProcess make;make.setProcessEnvironment(env);make.setWorkingDirectory(root_);make.start(git_,{"format-patch","--stdout","--no-signature","--no-thread",base+".."+tip});
        QVERIFY(make.waitForFinished(15000));QCOMPARE(make.exitCode(),0);const auto mailbox=make.readAllStandardOutput();QVERIFY(!mailbox.isEmpty());
        const auto inputPath=temp_.filePath(QString("mailbox-%1.mbox").arg(fixture_));QFile source(inputPath);QVERIFY(source.open(QIODevice::WriteOnly|QIODevice::NewOnly));QCOMPARE(source.write(mailbox),qint64(mailbox.size()));source.close();
        QTemporaryDir native,collision,fresh;QVERIFY(native.isValid()&&collision.isValid()&&fresh.isValid());QProcess split;split.setProcessEnvironment(env);split.setWorkingDirectory(native.path());split.start(git_,{"mailsplit","--mboxrd","-o."});
        QVERIFY(split.waitForStarted(10000));QCOMPARE(split.write(mailbox),qint64(mailbox.size()));split.closeWriteChannel();QVERIFY(split.waitForFinished(15000));QCOMPARE(split.exitCode(),0);QCOMPARE(split.readAllStandardOutput().trimmed(),QByteArray("2"));
        auto bytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        const auto one=bytes(native.filePath("0001")),two=bytes(native.filePath("0002"));QVERIFY(!one.isEmpty()&&!two.isEmpty());
        QFile old(collision.filePath("0002.eml"));QVERIFY(old.open(QIODevice::WriteOnly|QIODevice::NewOnly));QVERIFY(old.write("protected old mail")>0);old.close();
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,typedSplit=0,typedPublish=0;QString problem;QPointer<QDialog> acted;FixtureFileChooser chooser;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const Response&r){if(r.has_patch_input()){const auto &v=r.patch_input();
            if(v.status()=="split"&&v.files_size()==2&&QByteArray::fromStdString(v.files(0).data())==one&&QByteArray::fromStdString(v.files(1).data())==two)++typedSplit;
            if(v.has_split_publication()){const auto &p=v.split_publication();if(p.source_rechecked()&&p.members_size()==2&&p.members(0).state()==PATCH_SPLIT_PUBLISHED_VERIFIED&&p.members(1).state()==PATCH_SPLIT_PUBLISHED_VERIFIED)++typedPublish;}}});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>60000)problem="split mail output watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(phase==1||phase==3||phase==5){if(auto *f=qobject_cast<QFileDialog*>(d)){
                const bool directory=phase!=1;const auto path=phase==1?inputPath:phase==3?collision.path():fresh.path();
                if(!chooser.drive(f,path,directory,&w,[&]{++phase;},[&]{problem="actual selected mailbox/output changed";unwindFixtureModals();}))fail("exact selected path acceptance timeout");return;}}
            if(acted==d)return;acted=d;
            if(phase==0&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){for(auto *b:d->findChildren<QPushButton*>())if(b->text()=="拆分邮箱文件并预览邮件清单"){++phase;if(!postModal(b,"click"))fail("queue native split");return;}fail("split entry missing");return;}
            if(auto *t=d->findChild<QTableWidget*>("patchMailSplitRows")){
                auto *save=d->findChild<QPushButton*>("patchMailSplitSave");
                if(phase!=2||!save||!save->isEnabled()||t->rowCount()!=2||t->item(0,0)->text()!="0001.eml"||t->item(1,0)->text()!="0002.eml"||t->item(0,3)->text()!=QString::number(one.size())||t->item(1,3)->text()!=QString::number(two.size())){fail("actual split ordered native rows mismatch");return;}
                ++phase;if(!postModal(save,"click"))fail("queue explicit save selection");return;
            }
            if(auto *rows=d->findChild<QTableWidget*>("patchSplitOutputRows")){
                auto *status=d->findChild<QLabel*>("patchSplitOutputStatus");auto *again=d->findChild<QPushButton*>("patchSplitOutputChooseAnother");
                if(!rows||rows->rowCount()!=2||!status||!again){fail("output receipt missing");return;}
                if(phase==4){
                    if(!status->text().contains("已核验完成 0 项")||!rows->item(0,1)->text().contains("未写入")||!rows->item(1,1)->text().contains("保留原项")||!again->isEnabled()||QFileInfo::exists(collision.filePath("0001.eml"))||bytes(collision.filePath("0002.eml"))!="protected old mail"){fail("actual numbered collision not preserved");return;}
                    if(format=="sha1"&&!captureCommonFixture(d,"GD-092")){fail("actual collision capture");return;}++phase;if(!postModal(again,"click"))fail("queue another output directory");return;
                }
#ifdef Q_OS_LINUX
                if(phase!=7||!status->text().contains("已核验完成 2 项")||!rows->item(0,1)->text().contains("已新建并回读校验")||!rows->item(1,1)->text().contains("已新建并回读校验")||again->isEnabled()){fail("actual source-backed output receipt mismatch");return;}
                if(bytes(fresh.filePath("0001.eml"))!=one||bytes(fresh.filePath("0002.eml"))!=two){fail("actual native bytes not independently preserved");return;}
#else
                if(phase!=6||!status->text().contains("只读预览，不写入")||!status->text().contains("已核验完成 0 项")||QFileInfo::exists(fresh.filePath("0001.eml"))||QFileInfo::exists(fresh.filePath("0002.eml"))){fail("unsupported platform should remain read-only");return;}
#endif
                phase=8;d->reject();return;
            }
#ifdef Q_OS_LINUX
            if(phase==6){if(auto *box=identifiedMessage(d,"patchSplitPublishConfirm","确认只新建拆分邮件")){auto *yes=box->button(QMessageBox::Yes);if(!yes){fail("explicit new-only confirmation missing");return;}++phase;if(!postModal(yes,"click"))fail("queue explicit output consent");return;}}
#endif
            fail("unexpected mailbox output modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.patchMailTools_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==8&&!w.active_),qPrintable(fixtureModalState(w,phase)),65000);timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typedSplit,1);
#ifdef Q_OS_LINUX
        QCOMPARE(typedPublish,1);
#else
        QCOMPARE(typedPublish,0);
#endif
        QCOMPARE(bytes(inputPath),mailbox);QCOMPARE(bytes(collision.filePath("0002.eml")),QByteArray("protected old mail"));QVERIFY(!QFileInfo::exists(collision.filePath("0001.eml")));QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),localRef);QCOMPARE(read("focus.txt"),live);
    }
    void patchMailSeriesAndStripspaceRealDialogs(){
        QVERIFY(git({"branch","fixture-base"}));QVERIFY(git({"commit","-qm","patch fixture","-m","Signed-off-by: Fixture <unconfirmed@example.invalid>"}));
        const auto base=QString::fromUtf8(read(".git/refs/heads/fixture-base")).trimmed();const auto index=read(".git/index"),work=read("focus.txt"),headBefore=read(".git/refs/heads/main");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        const auto out=temp_.filePath("patch-series-out");QVERIFY(QDir().mkpath(out));const auto head=w.detailOid_;
        // One phase per actually observed dialog. Queue clicks/accepts to
        // return from the timer before a nested modal event loop starts.
        // Never retain or revisit a raw dialog/button across that loop, and
        // never recursively drive overlapping timers on the parent modal.
        enum Phase { ExportMenu,ExportRange,ExportResult,ExportNameCopied,FirstDirectory,FirstSaved,SecondDirectory,
            DuplicateWarning,SecondSaved,Recipient,DeliveryReview,DeliveryNameCopied,ExportClose,ExportDone,
            StripMenu,StripInput,StripResult,StripCopied,StripDone,SummaryMenu,SummaryRange,SummaryResult,SummaryCopied,Done };
        Phase phase=ExportMenu;QString problem;QByteArray firstPatch,firstCover;FixtureFileChooser chooser;
        bool generated=false,exportNameCopied=false,duplicate=false,deliveryBlocked=false,deliveryNameCopied=false,cleaned=false,summaryCopied=false;QString expectedSummary;
        auto readFile=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        auto post=[](QObject *object,const char *slot){return object&&QMetaObject::invokeMethod(object,slot,Qt::QueuedConnection);};
        auto named=[](QDialog *d,const QString &name)->QPushButton*{
            for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled())return b;return nullptr;};
        auto exactNames=[](QTableWidget *table){
            if(!table||table->rowCount()!=2||table->columnCount()!=4)return false;
            const QStringList names{"0000-cover-letter.patch","0001.patch"};
            for(int i=0;i<names.size();++i){
                const auto *item=table->item(i,0);if(!item||item->text()!=names[i]||item->toolTip()!=names[i]||
                    item->data(Qt::AccessibleTextRole).toString()!=names[i])return false;
            }
            return true;
        };
        auto fullNameWidth=[](QTableWidget *table){
            for(int i=0;i<table->rowCount();++i)if(table->columnWidth(0)<table->fontMetrics().horizontalAdvance(table->item(i,0)->text())+12)return false;
            return table->horizontalScrollBar()->maximum()==0;
        };
        QElapsedTimer deadline;deadline.start();QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="patch-series watchdog: "+fixtureModalState(w,int(phase));
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(w,int(phase));unwindFixtureModals();};
            auto click=[&](QPushButton *b,Phase next){if(!b||!b->isEnabled()){fail("expected enabled patch-mail action");return;}phase=next;if(!post(b,"click"))fail("cannot queue patch-mail button");};
            auto accept=[&](Phase next){phase=next;if(!post(d,"accept"))fail("cannot queue dialog acceptance");};
            auto close=[&](Phase next){phase=next;if(!post(d,"reject"))fail("cannot queue dialog closure");};
            if(phase==ExportMenu&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){click(named(d,tr("生成补丁系列")),ExportRange);return;}
            if(phase==ExportRange&&d->windowTitle()==QStringLiteral("生成本地补丁系列")){
                auto *from=d->findChild<QLineEdit*>("patchExportBase");auto *to=d->findChild<QLineEdit*>("patchExportTip");
                if(!from||!to){fail("missing exact patch range controls");return;}from->setText(base);to->setText(head);accept(ExportResult);return;}
            if(phase==ExportResult&&d->windowTitle()==QStringLiteral("生成补丁系列")){
                auto *t=d->findChild<QTableWidget*>("patchExportRows");
                generated=t&&t->rowCount()==2&&t->columnCount()==4&&t->item(0,0)&&t->item(1,0)&&
                    t->item(0,0)->text()=="0000-cover-letter.patch"&&t->item(1,0)->text()=="0001.patch";
                if(!generated||!exactNames(t)||!named(d,tr("关闭"))){fail("actual complete filename/accessibility or localized close missing");return;}
                // Wait for actual font/header/viewport layout rather than
                // immediately treating a pre-show column width as final.
                if(!fullNameWidth(t))return;
                t->setCurrentCell(0,0);t->selectRow(0);QApplication::clipboard()->setText("export filename fixture sentinel");
                click(d->findChild<QPushButton*>("patchExportCopyName"),ExportNameCopied);return;}
            if(phase==ExportNameCopied&&d->windowTitle()==QStringLiteral("生成补丁系列")){
                exportNameCopied=QApplication::clipboard()->text()=="0000-cover-letter.patch";
                if(!exportNameCopied||!captureCommonFixture(d,"GD-084-fixed-series")){fail("actual complete export filename clipboard or source capture mismatch");return;}
                click(d->findChild<QPushButton*>("patchExportSave"),FirstDirectory);return;}
            if((phase==FirstDirectory||phase==SecondDirectory)){
                if(auto *f=qobject_cast<QFileDialog*>(d)){
                    const auto next=phase==FirstDirectory?FirstSaved:DuplicateWarning;
                    if(!chooser.drive(f,out,true,&w,[&,next]{phase=next;},[&]{problem="output directory changed at real acceptance";unwindFixtureModals();}))
                        fail("actual output directory selection mismatch or chooser acceptance timed out");
                }return;}
            if(phase==FirstSaved&&d->windowTitle()==QStringLiteral("生成补丁系列")){
                firstPatch=readFile(QDir(out).filePath("0001.patch"));firstCover=readFile(QDir(out).filePath("0000-cover-letter.patch"));
                if(!firstPatch.contains("diff --git")||firstCover.isEmpty()||QDir(out).entryList(QDir::Files).size()!=2){fail("actual first-save output incomplete");return;}
                click(d->findChild<QPushButton*>("patchExportSave"),SecondDirectory);return;}
            if(phase==DuplicateWarning){
                if(auto *msg=qobject_cast<QMessageBox*>(d)){
                    if(!identifiedMessage(msg,"patchSaveDuplicateWarning",QStringLiteral("同名文件"))||msg->icon()!=QMessageBox::Warning||
                       !msg->text().contains(QStringLiteral("未覆盖任何文件"))||!msg->text().contains("0000-cover-letter.patch")){fail("unexpected duplicate warning identity or file");return;}
                    auto *ok=msg->button(QMessageBox::Ok);if(!ok||!ok->isEnabled()){fail("duplicate warning missing actual OK");return;}
                    duplicate=true;phase=SecondSaved;if(!post(ok,"click"))fail("cannot queue actual duplicate warning OK");
                }return;}
            if(phase==SecondSaved&&d->windowTitle()==QStringLiteral("生成补丁系列")){
                if(readFile(QDir(out).filePath("0001.patch"))!=firstPatch||readFile(QDir(out).filePath("0000-cover-letter.patch"))!=firstCover||
                    QDir(out).entryList(QDir::Files).size()!=2){fail("duplicate save changed actual output");return;}
                click(d->findChild<QPushButton*>("patchExportDelivery"),Recipient);return;}
            if(phase==Recipient){
                if(auto *input=qobject_cast<QInputDialog*>(d)){input->setTextValue("review@example.invalid");accept(DeliveryReview);}return;}
            if(phase==DeliveryReview&&d->windowTitle()==QStringLiteral("邮件发送 / 上传草稿复核")){
                bool zero=false,unconfirmed=false,disabled=false,recipientExact=false;for(auto *l:d->findChildren<QLabel*>()){zero|=l->text().contains(QStringLiteral("已发送 0，已上传 0"));recipientExact|=l->text().contains(QStringLiteral("拟定目标：review@example.invalid"));}
                auto *t=d->findChild<QTableWidget*>("patchDeliveryRows");
                if(!t||t->rowCount()!=2||t->columnCount()!=4||!exactNames(t)||!named(d,tr("关闭"))){fail("delivery policy table/full filename/close mismatch");return;}
                for(int i=0;i<t->rowCount();++i){auto *policy=t->item(i,3);if(!policy){fail("delivery policy cell absent");return;}
                    if(t->columnWidth(3)<t->fontMetrics().horizontalAdvance(policy->text())+12)return;
                    unconfirmed|=policy->text()==QStringLiteral("含额外地址，未确认")&&policy->foreground().color()==QColor(Qt::red);}
                for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("发送 / 上传（未开放）"))disabled=!b->isEnabled();
                deliveryBlocked=zero&&unconfirmed&&disabled&&recipientExact;
                if(!deliveryBlocked){fail("actual zero-send/unconfirmed address policy mismatch");return;}
                if(!fullNameWidth(t))return;
                t->setCurrentCell(0,0);t->selectRow(0);QApplication::clipboard()->setText("delivery filename fixture sentinel");
                click(d->findChild<QPushButton*>("patchDeliveryCopyName"),DeliveryNameCopied);return;}
            if(phase==DeliveryNameCopied&&d->windowTitle()==QStringLiteral("邮件发送 / 上传草稿复核")){
                deliveryNameCopied=QApplication::clipboard()->text()=="0000-cover-letter.patch";
                if(!deliveryNameCopied||!captureCommonFixture(d,"GD-089-local-mail-draft")){fail("actual complete delivery filename clipboard or source capture mismatch");return;}
                close(ExportClose);return;}
            if(phase==ExportClose&&d->windowTitle()==QStringLiteral("生成补丁系列")){close(ExportDone);return;}
            if(phase==StripMenu&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){click(named(d,tr("规范提交说明")),StripInput);return;}
            if(phase==StripInput&&d->windowTitle()==QStringLiteral("规范提交说明")){
                auto *edit=d->findChild<QTextEdit*>("patchStripInput");if(!edit){fail("stripspace input missing");return;}
                edit->setPlainText("# comment\n\nmessage  \n");accept(StripResult);return;}
            if(phase==StripResult&&d->windowTitle()==QStringLiteral("补丁 / 邮件只读预览")){
                auto *edit=d->findChild<QTextEdit*>("patchPreviewText");cleaned=edit&&edit->toPlainText()=="message\n";
                if(!cleaned){fail("actual stripspace output mismatch");return;}qInfo()<<"patch-mail fixture: actual stripspace copy";click(d->findChild<QPushButton*>("patchPreviewCopy"),StripCopied);return;}
            if(phase==StripCopied&&d->windowTitle()==QStringLiteral("补丁 / 邮件只读预览")){
                if(QApplication::clipboard()->text()!="message\n"){fail("actual clipboard output mismatch");return;}close(StripDone);return;}
            if(phase==SummaryMenu&&d->windowTitle()==QStringLiteral("本地补丁与邮件")){click(named(d,tr("生成本地合入请求摘要")),SummaryRange);return;}
            if(phase==SummaryRange&&d->windowTitle()==QStringLiteral("生成本地合入请求")){
                auto *from=d->findChild<QLineEdit*>("patchExportBase");auto *to=d->findChild<QLineEdit*>("patchExportTip");if(!from||!to){fail("actual summary fixed range controls absent");return;}from->setText(base);to->setText(head);accept(SummaryResult);return;}
            if(phase==SummaryResult&&d->windowTitle()==QStringLiteral("本地合入请求草稿")){
                auto *edit=d->findChild<QTextEdit*>();const auto original=edit?edit->toPlainText():QString();
                if(!edit||edit->isReadOnly()||!original.contains(base)||!original.contains(head)||!original.contains("patch fixture")||!original.contains("focus.txt")){fail("actual native request summary mismatch");return;}
                // The summary copy is a different real button connected to
                // another block-local dialog widget; verify edited text too.
                expectedSummary=original+QStringLiteral("\nfixture local-only draft edit");edit->setPlainText(expectedSummary);
                qInfo()<<"patch-mail fixture: actual editable summary copy";click(named(d,tr("复制可编辑请求摘要")),SummaryCopied);return;}
            if(phase==SummaryCopied&&d->windowTitle()==QStringLiteral("本地合入请求草稿")){
                summaryCopied=!expectedSummary.isEmpty()&&QApplication::clipboard()->text()==expectedSummary;if(!summaryCopied){fail("actual editable summary clipboard mismatch");return;}close(Done);return;}
        });
        timer.start();postModal(w.patchMailTools_,"click");
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==ExportDone&&!w.active_),qPrintable(fixtureModalState(w,int(phase))),35000);QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QVERIFY(generated&&exportNameCopied&&duplicate&&deliveryBlocked&&deliveryNameCopied);QVERIFY(firstPatch.contains("diff --git"));QVERIFY(!firstCover.isEmpty());
        QApplication::clipboard()->setText(QStringLiteral("patch-mail fixture sentinel"));
        phase=StripMenu;deadline.restart();postModal(w.patchMailTools_,"click");QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==StripDone&&!w.active_),qPrintable(fixtureModalState(w,int(phase))),35000);
        QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(cleaned);QCOMPARE(QApplication::clipboard()->text(),QString("message\n"));
        QApplication::clipboard()->setText(QStringLiteral("patch-mail summary fixture sentinel"));phase=SummaryMenu;deadline.restart();postModal(w.patchMailTools_,"click");
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==Done&&!w.active_),qPrintable(fixtureModalState(w,int(phase))),35000);timer.stop();
        QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(summaryCopied);QCOMPARE(QApplication::clipboard()->text(),expectedSummary);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),headBefore);
    }
    void mergeStrategyKeepsTreeThenComparesNative(){
        QVERIFY(git({"commit","-qam","clean fixture"}));QVERIFY(git({"branch","source"}));QVERIFY(write("focus.txt","target\n"));QVERIFY(git({"commit","-qam","target"}));QVERIFY(git({"switch","-q","source"}));QVERIFY(write("incoming.txt","incoming\n",true));QVERIFY(git({"add","incoming.txt"}));QVERIFY(git({"commit","-qm","source"}));const auto source=QString::fromUtf8(read(".git/refs/heads/source")).trimmed();QVERIFY(git({"switch","-q","main"}));
        const auto before=read(".git/index");MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int step=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto click=[&](const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if(d->windowTitle()==QStringLiteral("固定合并策略预演")){auto *inputs=d->findChild<QTextEdit*>("mergeStrategySources");auto *mode=d->findChild<QComboBox*>("mergeStrategyMode");if(step==0){inputs->setPlainText(source);mode->setCurrentIndex(1);++step;click("开始策略预演");}else if(step==2&&inputs->toPlainText()==source){mode->setCurrentIndex(0);++step;click("开始策略预演");}return;}
            if(d->windowTitle()==QStringLiteral("固定合并策略结果")){auto *t=d->findChild<QTableWidget*>("mergeStrategySteps");if(step==1&&t&&t->rowCount()==1&&t->item(0,5)->text()=="0"){++step;click("调整策略或来源顺序");}else if(step==3&&t&&t->rowCount()==1&&t->item(0,5)->text()=="1"){++step;d->reject();}}
        });timer.start();auto *b=w.findChild<QPushButton*>("mergeStrategyButton");QVERIFY(b);b->click();QTRY_VERIFY_WITH_TIMEOUT(step==4&&!w.active_,30000);timer.stop();QCOMPARE(read(".git/index"),before);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("incoming.txt")));
    }
    void mailmapUnmatchedExactIdentityActualDialog_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void mailmapUnmatchedExactIdentityActualDialog(){
        QFETCH(QString,format);const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(write(".mailmap","Mapped <mapped@example.invalid> Match <old@example.invalid>\n",true));QVERIFY(git({"add",".mailmap"}));QVERIFY(git({"commit","-qm","fixed map"}));
        const auto tip=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(write(".mailmap","Wrong <wrong@example.invalid> <CaseSensitive@example.invalid>\n"));QVERIFY(git({"config","mailmap.file",QDir(root_).filePath(".mailmap")}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),config=read(".git/config"),map=read(".mailmap");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.detailOid_==tip,30000);
        const auto identity=QStringLiteral("Unmatched   <CaseSensitive@example.invalid>");int phase=0,typed=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_mailmap()){const auto &v=r.mailmap();if(v.has_query()&&v.query().oid()==tip.toStdString()&&!v.mapped()&&v.normalized()==identity.toStdString()&&v.mailmap_blob().size()==size_t(format=="sha256"?64:40))++typed;}});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="mailmap unmatched watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(auto *input=qobject_cast<QInputDialog*>(d)){if(phase!=0){fail("unexpected identity input");return;}input->setTextValue(identity);++phase;if(!postModal(input,"accept"))fail("queue fixed identity");return;}
            if(auto *table=d->findChild<QTableWidget*>("mailmapResults")){
                auto *status=d->findChild<QLabel*>("mailmapStatus"),*source=d->findChild<QLabel*>("mailmapSource");
                if(phase!=1||!status||!source||!status->text().contains("未映射")||!status->text().contains("保留原身份")||!source->text().contains(tip)||table->rowCount()!=1||table->columnCount()!=2||!table->item(0,0)||!table->item(0,1)||table->item(0,0)->text()!=identity||table->item(0,1)->text()!=identity){fail("actual unmatched identity was changed");return;}
                if(format=="sha1"&&!captureCommonFixture(d,"GD-083")){fail("capture actual mapping boundary");return;}++phase;d->reject();return;
            }
            fail("unexpected map dialog");
        });
        auto *entry=w.findChild<QPushButton*>("fixedMailmap");QVERIFY(entry);deadline.start();timer.start();QVERIFY(postModal(entry,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(typed,1);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip.toUtf8()+'\n');QCOMPARE(read(".git/config"),config);QCOMPARE(read(".mailmap"),map);QVERIFY(base!=tip);
    }
    void fixedMailmapShowsOriginalAndCanonical(){
        QVERIFY(write(".mailmap","Canonical <new@example.invalid> Fixture <old@example.invalid>\n"));QVERIFY(git({"add",".mailmap"}));QVERIFY(git({"commit","-qm","map"}));QVERIFY(write(".mailmap","Wrong <live@example.invalid> <old@example.invalid>\n"));
        const auto before=read(".git/index");MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.detailOid_.isEmpty(),30000);
        bool matched=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            if(auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget())){input->setTextValue("Fixture <old@example.invalid>");input->accept();return;}
            auto *dlg=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dlg||dlg->windowTitle()!=QStringLiteral("作者身份映射结果"))return;
            auto *t=dlg->findChild<QTableWidget*>("mailmapResults");matched=t&&t->item(0,0)->text()=="Fixture <old@example.invalid>"&&t->item(0,1)->text()=="Canonical <new@example.invalid>";dlg->reject();
        });timer.start();auto *b=w.findChild<QPushButton*>("fixedMailmap");QVERIFY(b);b->click();QTRY_VERIFY_WITH_TIMEOUT(matched&&!w.active_,30000);timer.stop();QCOMPARE(read(".git/index"),before);QVERIFY(read(".mailmap").contains("Wrong"));
    }
    void externalDiffPolicyRetainsExactPreviewSelection(){
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        w.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&w.files_->rowCount()>0,30000);w.files_->selectRow(0);w.previewOpen_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!w.active_&&!w.previewPath_.isEmpty()&&w.pages_->currentWidget()==w.previewPage_,30000);
        const auto path=w.previewPath_;const auto base=w.baseOid_,oid=w.detailOid_;bool blocked=false;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||d->windowTitle()!=QStringLiteral("外部差异工具"))return;for(auto *b:d->findChildren<QPushButton*>())if(b->text()==QStringLiteral("启动外部工具（未授权）"))blocked=!b->isEnabled();d->reject();
        });timer.start();w.externalDiffPolicy_->click();QTRY_VERIFY_WITH_TIMEOUT(blocked&&!w.active_,30000);timer.stop();QCOMPARE(w.previewPath_,path);QCOMPARE(w.baseOid_,base);QCOMPARE(w.detailOid_,oid);QCOMPARE(w.pages_->currentWidget(),w.previewPage_);
    }
    void mergeCurrentBranchReviewRecomputesFastForwardAndBlocksWrites(){
        QVERIFY(git({"commit","-qam","clean"}));QVERIFY(git({"branch","side"}));QVERIFY(write("left.txt","left\n",true));QVERIFY(git({"add","left.txt"}));QVERIFY(git({"commit","-qm","left"}));
        QVERIFY(git({"switch","-qc","ff"}));QVERIFY(write("fast.txt","fast\n",true));QVERIFY(git({"add","fast.txt"}));QVERIFY(git({"commit","-qm","fast"}));
        QVERIFY(git({"switch","side"}));QVERIFY(write("right.txt","right\n",true));QVERIFY(git({"add","right.txt"}));QVERIFY(git({"commit","-qm","right"}));QVERIFY(git({"switch","main"}));
        const auto before=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),work=read("focus.txt");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;bool targetBound=false,diverged=false,fast=false,captured=false;QTimer timer;timer.setInterval(20);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto click=[&](const QString&name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name&&b->isEnabled()){b->click();return;}};
            if((stage==0||stage==2)&&d->findChild<QComboBox*>("mergeSourceBranch")){
                auto *source=d->findChild<QComboBox*>("mergeSourceBranch");auto *target=d->findChild<QLabel*>("mergeFixedTarget");targetBound=target&&target->text().contains(QString::fromUtf8(tip).trimmed());
                const auto name=stage==0?QString("refs/heads/side"):QString("refs/heads/ff");for(int i=0;i<source->count();++i)if(source->itemText(i).contains(name)){source->setCurrentIndex(i);++stage;click("计算合并预览");return;}
                d->reject();return;
            }
            if(stage==1||stage==3){auto *ff=d->findChild<QRadioButton*>("mergeStrategyFF");auto *squash=d->findChild<QRadioButton*>("mergeStrategySquash");auto *args=d->findChild<QLabel*>("mergeStrategyArgs");auto *start=d->findChild<QPushButton*>("mergeExecuteBlocked");auto *table=d->findChild<QTableWidget*>("mergePreviewPaths");
                if(!ff||!squash||!args||!start||!table||table->rowCount()!=1){d->reject();return;}
                if(stage==1){squash->click();auto *footer=d->findChild<QDialogButtonBox*>();auto *commandScroll=d->findChild<QScrollArea*>("mergeCommandPreviewScroll");diverged=commandScroll&&commandScroll->widget()==args&&!ff->isEnabled()&&!start->isEnabled()&&footer&&footer->isAncestorOf(start)&&start->isVisible()&&start->visibleRegion().boundingRect().height()>=start->height()-2&&args->property("commandPreview").toBool()&&args->textInteractionFlags().testFlag(Qt::TextSelectableByMouse)&&!table->showGrid()&&table->verticalHeader()->isHidden()&&args->text().contains("--squash")&&args->height()>=args->fontMetrics().lineSpacing()*3&&table->item(0,0)->text()=="right.txt";if(diverged)captured=captureCommonFixture(d,"GD-004");++stage;click("重选来源（当前分支）");return;}
                ff->click();fast=ff->isEnabled()&&!start->isEnabled()&&args->text().contains("--ff-only")&&table->item(0,0)->text()=="fast.txt";++stage;d->reject();return;
            }d->reject();
        });
        timer.start();w.topMerge_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();QVERIFY(targetBound&&diverged&&fast&&captured);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read("focus.txt"),work);QVERIFY(!QFile::exists(QDir(root_).filePath("right.txt")));QVERIFY(!QFile::exists(QDir(root_).filePath("fast.txt")));
    }
#if defined(Q_OS_UNIX)
    void mergePreviewNativeConflictWithoutPathsActualDialog_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void mergePreviewNativeConflictWithoutPathsActualDialog(){
        QFETCH(QString,format);QVERIFY(git({"commit","-qam","base fixture"}));QVERIFY(git({"branch","source"}));
        QVERIFY(write("focus.txt","left conflict\n"));QVERIFY(git({"commit","-qam","left"}));
        QVERIFY(git({"switch","source"}));QVERIFY(write("focus.txt","right conflict\n"));QVERIFY(git({"commit","-qam","right"}));QVERIFY(git({"switch","main"}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),side=read(".git/refs/heads/source"),live=read("focus.txt");
        QTemporaryDir provider;QVERIFY(provider.isValid());const auto trace=provider.filePath("actual-native-output"),wrapper=provider.filePath("fixture-git");
        auto quote=[](QString s){return QString("'")+s.replace("'","'\\''")+"'";};
        const auto actual=quote(git_),out=quote(trace);const auto n=tip.trimmed().size()+1;
        QFile script(wrapper);QVERIFY(script.open(QIODevice::WriteOnly|QIODevice::NewOnly));
        const auto body=QStringLiteral("#!/bin/sh\nfor arg do\n if [ \"$arg\" = merge-tree ]; then\n  %1 \"$@\" > %2\n  status=$?\n  if [ \"$status\" -eq 1 ]; then\n   dd if=%2 bs=1 count=%3 2>/dev/null\n   exit 1\n  fi\n  cat %2\n  exit \"$status\"\n fi\ndone\nexec %1 \"$@\"\n").arg(actual,out).arg(n).toUtf8();
        QCOMPARE(script.write(body),qint64(body.size()));QVERIFY(script.flush());script.close();QVERIFY(QFile::setPermissions(wrapper,QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
        MainWindow w;w.show();w.gitPath_=wrapper;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0;bool typed=false;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_merge_preview()){const auto &v=r.merge_preview();typed=v.status()==gitdock::v1::MERGE_PREVIEW_CONFLICT&&v.total()==0&&v.entries_size()==0&&v.result_tree_oid().empty();}});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="pathless merge watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(auto *source=d->findChild<QComboBox*>("mergeSourceBranch")){
                int i=source->findData(QString::fromUtf8(side).trimmed());QPushButton *go=nullptr;for(auto *b:d->findChildren<QPushButton*>())if(b->text()=="计算合并预览")go=b;
                if(phase||i<0||!go||!go->isEnabled()){fail("actual source picker invalid");return;}source->setCurrentIndex(i);++phase;if(!postModal(go,"click"))fail("queue preview");return;
            }
            if(auto *finding=d->findChild<QLabel*>("mergePreviewFinding")){
                auto *table=d->findChild<QTableWidget*>("mergePreviewPaths");auto *inspect=d->findChild<QPushButton*>("mergePreviewInspect");auto *start=d->findChild<QPushButton*>("mergeExecuteBlocked");auto *message=d->findChild<QPushButton*>("mergeMessageDraftAction");auto *ff=d->findChild<QRadioButton*>("mergeStrategyFF");
                QFile raw(trace);if(!raw.open(QIODevice::ReadOnly)){fail("actual Git output missing");return;}const auto records=raw.readAll().split('\0');
                if(phase!=1||records.isEmpty()||records.front().size()!=n-1||!records.contains("focus.txt")||!finding->text().contains("未通过模拟")||finding->text().contains("临时树摘要")||!table||table->rowCount()!=0||!inspect||inspect->isEnabled()||!start||start->isEnabled()||!message||message->isEnabled()||!ff||ff->isEnabled()){fail("pathless native conflict must require manual review");return;}
                if(!captureCommonFixture(d,"GD-074")){fail("capture actual pathless conflict");return;}++phase;d->reject();return;
            }
            fail("unexpected pathless merge modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.topMerge_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(typed);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/source"),side);QCOMPARE(read("focus.txt"),live);
    }
#endif
    void mergeFileUnavailableBaseAndBinaryActualDialogs_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void mergeFileUnavailableBaseAndBinaryActualDialogs(){
        QFETCH(QString,format);
        QVERIFY(write("binary.bin",QByteArray("base\0bytes",10),true));QVERIFY(git({"add","--","binary.bin"}));QVERIFY(git({"commit","-qm","base conflict"}));
        QVERIFY(git({"branch","source"}));
        QVERIFY(write("added.txt","left addition\n",true));QVERIFY(write("binary.bin",QByteArray("left\0bytes",10)));
        QVERIFY(git({"add","--","added.txt","binary.bin"}));QVERIFY(git({"commit","-qm","left"}));
        QVERIFY(git({"switch","source"}));QVERIFY(write("added.txt","right addition\n",true));QVERIFY(write("binary.bin",QByteArray("right\0bytes",11)));
        QVERIFY(git({"add","--","added.txt","binary.bin"}));QVERIFY(git({"commit","-qm","right"}));QVERIFY(git({"switch","main"}));
        const auto index=read(".git/index"),head=read(".git/HEAD"),tip=read(".git/refs/heads/main"),side=read(".git/refs/heads/source"),added=read("added.txt"),bin=read("binary.bin");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,results=0,three=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;QTimer timer;timer.setInterval(10);
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response&r){if(r.has_merge_conflict())++results;if(r.has_three_way_file())++three;});
        connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="merge unavailable watchdog: "+fixtureModalState(w,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto fail=[&](QString why){problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            auto named=[&](const QString&name)->QPushButton*{for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name)return b;return nullptr;};
            if(auto *source=d->findChild<QComboBox*>("mergeSourceBranch")){
                if(phase!=0){fail("unexpected source picker");return;}
                int i=source->findData(QString::fromUtf8(side).trimmed());auto *go=named("计算合并预览");
                if(i<0||!go||!go->isEnabled()){fail("actual selected source absent");return;}
                source->setCurrentIndex(i);++phase;if(!postModal(go,"click"))fail("queue preview");return;
            }
            if(auto *paths=d->findChild<QTableWidget*>("mergePreviewPaths")){
                if((phase!=1&&phase!=3)||paths->rowCount()!=2){fail("actual two conflict paths");return;}
                auto *finding=d->findChild<QLabel*>("mergePreviewFinding");auto *inspect=d->findChild<QPushButton*>("mergePreviewInspect");
                const auto path=phase==1?QStringLiteral("added.txt"):QStringLiteral("binary.bin");int row=-1;
                for(int i=0;i<paths->rowCount();++i)if(paths->item(i,0)&&paths->item(i,0)->text()==path)row=i;
                if(row<0||!finding||!finding->text().contains("发现冲突")||!inspect){fail("actual conflict classification absent");return;}
                paths->setCurrentCell(row,0);paths->selectRow(row);if(!inspect->isEnabled()){fail("actual row not selectable");return;}
                ++phase;if(!postModal(inspect,"click"))fail("queue three-side review");return;
            }
            if(auto *reason=d->findChild<QLabel*>("threeWayFileUnavailable")){
                auto *table=d->findChild<QTableWidget*>("conflictObservedSides");auto *draft=d->findChild<QTextEdit*>("conflictTextDraft");
                if((phase!=2&&phase!=4)||!reason->text().contains("可用")||!table||!draft||!draft->isReadOnly()){fail("unavailable reason/draft missing");return;}
                for(const auto *name:{"threeWayFileSimulate","threeWayFileReuse","threeWayFileOurs","threeWayFileTheirs","conflictResolveBlocked"}){
                    auto *b=d->findChild<QPushButton*>(name);if(!b||b->isEnabled()){fail("nonmergeable text action enabled");return;}
                }
                if(phase==2){
                    if(!reason->text().contains("不能用空文件冒充基准")||table->rowCount()!=1||table->item(0,1)||!table->item(0,2)||!table->item(0,3)||table->item(0,2)->text()!="left addition"||table->item(0,3)->text()!="right addition"){fail("actual missing base not preserved");return;}
                    if(!captureCommonFixture(d,"GD-075")){fail("capture actual unavailable base");return;}
                    auto *back=named("返回合并预览");if(!back||!back->isEnabled()){fail("return to select usable base absent");return;}++phase;if(!postModal(back,"click"))fail("queue reselect");return;
                }
                if(!reason->text().contains("普通 UTF-8 文本")||table->rowCount()!=0){fail("binary must not be rendered as mergeable text");return;}
                ++phase;d->reject();return;
            }
            fail("unexpected merge boundary modal");
        });
        deadline.start();timer.start();QVERIFY(postModal(w.topMerge_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==5&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QCOMPARE(results,2);QCOMPARE(three,0);
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),tip);QCOMPARE(read(".git/refs/heads/source"),side);QCOMPARE(read("added.txt"),added);QCOMPARE(read("binary.bin"),bin);
    }
    void mergeRequestedFastForwardOnlyDivergenceNeverFallsBack_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");}
    void mergeRequestedFastForwardOnlyDivergenceNeverFallsBack(){
        QFETCH(QString,format);Q_UNUSED(format);
        QVERIFY(git({"commit","-qam","clean"}));const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();
        QVERIFY(git({"branch","side"}));QVERIFY(write("left.txt","left\n",true));QVERIFY(git({"add","--","left.txt"}));QVERIFY(git({"commit","-qm","left"}));
        const auto main=read(".git/refs/heads/main");const auto mainOid=QString::fromUtf8(main).trimmed();
        QVERIFY(git({"switch","-q","-c","ff"}));QVERIFY(write("fast.txt","fast\n",true));QVERIFY(git({"add","--","fast.txt"}));QVERIFY(git({"commit","-qm","fast"}));
        const auto fastRef=read(".git/refs/heads/ff");const auto fastOid=QString::fromUtf8(fastRef).trimmed();
        QVERIFY(git({"switch","-q","side"}));QVERIFY(write("right.txt","right\n",true));QVERIFY(git({"add","--","right.txt"}));QVERIFY(git({"commit","-qm","right"}));
        const auto sideRef=read(".git/refs/heads/side");const auto sideOid=QString::fromUtf8(sideRef).trimmed();QVERIFY(git({"switch","-q","main"}));
        QVERIFY(base!=mainOid&&base!=sideOid&&sideOid!=mainOid&&fastOid!=mainOid);
        const auto index=read(".git/index"),head=read(".git/HEAD"),work=read("focus.txt"),left=read("left.txt"),log=read(".git/logs/HEAD"),config=read(".git/config");
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int phase=0,receipts=0;bool blocked=false,recomputed=false;gitdock::v1::MergePreview actual;
        QVERIFY(disconnect(&w.core_,&CoreClient::response,&w,&MainWindow::result));
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(r.has_merge_preview()){++receipts;actual=r.merge_preview();}});
        connect(&w.core_,&CoreClient::response,&w,&MainWindow::result);
        const auto initialRequests=w.id_;MaintenanceCaptureDriver guard;QTimer timer;timer.setInterval(15);
        connect(&timer,&QTimer::timeout,&w,[&]{auto *d=guard.next(w,phase);if(!d)return;auto fail=[&](const QString &why){guard.fail(w,phase,why);};
            if(phase==0||phase==2){
                auto *source=d->findChild<QComboBox*>("mergeSourceBranch"),*mode=d->findChild<QComboBox*>("mergeRequestedMode");auto *target=d->findChild<QLabel*>("mergeFixedTarget");
                auto *buttons=d->findChild<QDialogButtonBox*>();QAbstractButton *go=nullptr;if(buttons)for(auto *b:buttons->buttons())if(buttons->buttonRole(b)==QDialogButtonBox::AcceptRole)go=b;
                if(!source||!mode||!target||!target->text().contains(mainOid)||!go||!go->isEnabled()){fail("exact fixed source/target/strategy selector absent");return;}
                const auto desired=phase==0?sideOid:fastOid;const int pick=source->findData(desired);
                const int ffMode=mode->findData(int(MainWindow::MergeDraftMode::FastForward));
                if(pick<0||ffMode<0||(phase==2&&mode->currentIndex()!=ffMode)){fail("actual source absent or initial ff-only intent not retained across reselect");return;}
                source->setCurrentIndex(pick);if(phase==0)mode->setCurrentIndex(ffMode);
                if(source->currentData().toString()!=desired||mode->currentIndex()!=ffMode){fail("actual exact source/mode selection not reflected");return;}
                ++phase;guard.post(w,phase,go,"click");return;
            }
            if(phase==1||phase==3){
                auto *ff=d->findChild<QRadioButton*>("mergeStrategyFF"),*normal=d->findChild<QRadioButton*>("mergeStrategyCommit"),*squash=d->findChild<QRadioButton*>("mergeStrategySquash");
                auto *args=d->findChild<QLabel*>("mergeStrategyArgs"),*reason=d->findChild<QLabel*>("mergeStrategyStatus");
                auto *execute=d->findChild<QPushButton*>("mergeExecuteBlocked"),*message=d->findChild<QPushButton*>("mergeMessageDraftAction"),*again=d->findChild<QPushButton*>("mergeReselectSource");
                auto *paths=d->findChild<QTableWidget*>("mergePreviewPaths");
                const bool diverged=phase==1;const auto source=diverged?sideOid:fastOid;const auto ancestor=diverged?base:mainOid;
                const bool typed=receipts==(diverged?1:2)&&actual.tree_id()==w.repo_.tree_id()&&actual.left_oid()==mainOid.toStdString()&&actual.right_oid()==source.toStdString()&&actual.base_oid()==ancestor.toStdString()&&actual.status()==(diverged?gitdock::v1::MERGE_PREVIEW_CLEAN:gitdock::v1::MERGE_PREVIEW_FAST_FORWARD)&&actual.total()==1&&actual.entries_size()==1&&actual.entries(0).path_key()==(diverged?"right.txt":"fast.txt");
                const bool intent=ff&&normal&&squash&&ff->isChecked()&&!normal->isChecked()&&!squash->isChecked()&&ff->isEnabled()!=diverged&&args&&args->text().startsWith("git merge --ff-only "+source)&&args->text().contains(mainOid)&&!args->text().contains("--no-ff")&&!args->text().contains("--squash");
                const bool controls=execute&&!execute->isEnabled()&&message&&!message->isEnabled()&&again&&again->isEnabled()&&paths&&paths->rowCount()==1&&paths->item(0,0)->text()==(diverged?"right.txt":"fast.txt")&&reason&&reason->text().contains(diverged?QStringLiteral("保留仅快进，不会自动改成普通合并或压缩合并"):QStringLiteral("固定历史允许快进"));
                if(!typed||!intent||!controls){fail(QStringLiteral("actual ff-only result mismatch: typed=%1 intent=%2 blockedControls=%3 receipts=%4").arg(typed).arg(intent).arg(controls).arg(receipts));return;}
                const auto req=w.id_;execute->click();message->click();if(w.id_!=req||w.active_||!ff->isChecked()||normal->isChecked()||squash->isChecked()){fail("blocked ff-only action launched a request or silently changed mode");return;}
                if(diverged){
                    blocked=execute->text().contains(QStringLiteral("仅快进已阻止"))&&reason->text().contains(QStringLiteral("共同祖先不是目标提交"));
                    if(!blocked||!guard.capture(w,phase,d,"GD-004-ff-only-blocked")){if(!blocked)fail("explicit ff-only divergence blocker absent");return;}
                    ++phase;guard.post(w,phase,again,"click");return;
                }
                recomputed=execute->text().contains(QStringLiteral("尚未开放写入"));
                if(!recomputed||!guard.capture(w,phase,d,"GD-004-ff-only-recomputed")){if(!recomputed)fail("actual recomputed ff-only preview must still block writes");return;}
                ++phase;guard.post(w,phase,d,"reject");return;
            }
            fail("unexpected ff-only merge review modal");
        });
        guard.begin();timer.start();QVERIFY(postModal(w.topMerge_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!guard.problem.isEmpty()||(phase==4&&!w.active_),qPrintable(fixtureModalState(w,phase)),35000);
        timer.stop();QVERIFY2(guard.problem.isEmpty(),qPrintable(guard.problem));QVERIFY(blocked&&recomputed);QCOMPARE(receipts,2);QCOMPARE(w.id_,initialRequests+2);
        QVERIFY(guard.captures==QSet<QString>({"GD-004-ff-only-blocked","GD-004-ff-only-recomputed"}));
        QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),main);QCOMPARE(read(".git/refs/heads/side"),sideRef);QCOMPARE(read(".git/refs/heads/ff"),fastRef);QCOMPARE(read(".git/logs/HEAD"),log);QCOMPARE(read(".git/config"),config);QCOMPARE(read("focus.txt"),work);QCOMPARE(read("left.txt"),left);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath("right.txt")));QVERIFY(!QFileInfo::exists(QDir(root_).filePath("fast.txt")));
    }

    void mergeMessageDraftRealDialogPreservesRepository(){
        QVERIFY(git({"commit","-qam","clean"}));QVERIFY(git({"switch","-qc","source"}));QVERIFY(write("incoming.txt","new\n",true));QVERIFY(git({"add","incoming.txt"}));QVERIFY(git({"commit","-qm","incoming feature"}));QVERIFY(git({"switch","main"}));
        const auto before=read(".git/index");MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        int stage=0;QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;auto click=[&](const QString&name){for(auto *p:d->findChildren<QPushButton*>())if(p->text()==name&&p->isEnabled()){p->click();return;}};
            if(stage==0&&d->windowTitle()==QStringLiteral("本地分支比较（只读）")){for(auto *c:d->findChildren<QComboBox*>()){auto name=c->accessibleName()==QStringLiteral("左侧分支")?"refs/heads/main":"refs/heads/source";for(int i=0;i<c->count();++i)if(c->itemText(i).contains(name)){c->setCurrentIndex(i);break;}}++stage;click("开始比较");}
            else if(stage==1&&d->windowTitle()==QStringLiteral("分支历史对照")){++stage;click("合并预览（右到左）");}
            else if(stage==2&&d->windowTitle()==QStringLiteral("隔离合并预览（只读）")){++stage;click("生成合并说明草稿");}
            else if(stage==3&&d->windowTitle()==QStringLiteral("合并说明草稿")){auto *edit=d->findChild<QTextEdit*>();if(edit&&edit->toPlainText().contains("incoming feature")){edit->setPlainText("manual explanation");++stage;click("使用合并说明");}}
        });timer.start();w.branchCompare_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==4&&!w.active_,30000);timer.stop();
        QCOMPARE(w.mergeMessageDraft_,QString("manual explanation"));QVERIFY(w.commitMessageDraft_.isEmpty());QCOMPARE(read(".git/index"),before);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("incoming.txt")));
    }
    void ordinaryFileActualSelectedRawConsentAndStaleTarget(){
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));
        QVERIFY(write("collision.txt","collision fixture",true));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool rawOk=false,collisionOk=false,changed=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryFilePlanRun")){
                auto *list=d->findChild<QListWidget*>("ordinaryFileTrackedKeys");
                for(int i=0;i<list->count();++i)if(list->item(i)->data(Qt::UserRole).toByteArray()=="focus.txt")list->item(i)->setSelected(true);
                d->findChild<QComboBox*>("ordinaryFileKind")->setCurrentIndex(1);
                d->findChild<QLineEdit*>("ordinaryFileTarget")->setText("collision.txt");d->findChild<QCheckBox*>("ordinaryFileRawConsent")->setChecked(true);run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(auto *yes=box->button(QMessageBox::Yes)){yes->click();return;}}
            if(auto *rows=d->findChild<QTableWidget*>("ordinaryFilePlanRows")){
                auto *target=d->findChild<QLabel*>("ordinaryFileTargetStatus");
                rawOk=rows->rowCount()==1&&rows->item(0,0)->text()=="focus.txt"&&rows->item(0,4)->text().contains(QStringLiteral("原始字节不同"));
                collisionOk=target&&target->text().contains("collision.txt")&&target->text().contains(QStringLiteral("普通文件"));
                if(stage==0){++stage;changed=write("collision.txt","external changed larger fixture");d->findChild<QPushButton*>("ordinaryFileRecheck")->click();return;}
            }
            d->reject();
        });
        timer.start();window.ordinaryFile_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==1&&!window.active_&&window.status_->text().contains(QStringLiteral("旧预检失效")),30000);
        QVERIFY(rawOk&&collisionOk&&changed);timer.stop();
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }

    void ordinaryStashActualRecordSelectionNoSourceWrites(){
        QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(write("focus.txt","stash fixture\n"));QVERIFY(write("extra.txt","untracked fixture",true));
        QVERIFY(git({"stash","push","--include-untracked","-m","ordinary fixture"}));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),stash=read(".git/refs/stash"),ref=read(".git/refs/heads/main");
        bool actualChoice=false,planOk=false;int stage=0;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *list=d->findChild<QListWidget*>("ordinaryStashChoices")){
                actualChoice=list->count()==1&&list->item(0)->data(Qt::UserRole).toString().toUtf8()==stash.trimmed();
                list->setCurrentRow(0);d->findChild<QPushButton*>("ordinaryStashSelect")->click();++stage;return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryFilePlanRun")){run->click();return;}
            if(auto *status=d->findChild<QLabel*>("ordinaryFileStashStatus")){
                planOk=status->text().contains("focus.txt")&&status->text().contains(QStringLiteral("有限"))&&d->findChild<QLabel*>("ordinaryFilePlanStatus")->text().contains(QStringLiteral("执行禁止"));++stage;d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ordinaryStash_->click();QTRY_VERIFY_WITH_TIMEOUT(stage==2&&!window.active_,30000);QVERIFY(actualChoice&&planOk);
        timer.stop();QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/stash"),stash);QCOMPARE(read(".git/refs/heads/main"),ref);
    }

    void staleDurableMutationReceiptIsVisibleWithoutReapplyingOldView(){
        using namespace gitdock::v1;
        MainWindow window;window.show();
        Request request;request.set_request_id(41);request.set_generation(17);
        auto *q=request.mutable_durable_restore_target();q->set_execute(true);q->set_explicitly_selected(true);q->set_expected_lease(std::string(64,'a'));
        q->set_target_parent("/fixture/parent");q->set_target_leaf("restored");q->mutable_backup()->set_tree_id("old-tree");
        window.generation_=18;window.active_=MainWindow::Job{MainWindow::Kind::DurableRestoreTarget,request};
        Response response;response.set_request_id(41);response.set_generation(17);
        auto *v=response.mutable_durable_restore_target();*v->mutable_query()=*q;v->set_lease(q->expected_lease());
        v->set_status("partial_staging_retained");v->set_target_path("/fixture/parent/restored");v->set_staging_path("/fixture/parent/.gitdock-restore-fixture");
        bool noticed=false,unexpected=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *box=qobject_cast<QMessageBox*>(QApplication::activeModalWidget());if(!box)return;
            if(identifiedMessage(box,"detachedMutationReceipt",QStringLiteral("原写入任务结果"))&&box->icon()==QMessageBox::Information&&box->button(QMessageBox::Close)){
                noticed=box->text().contains("/fixture/parent/restored")&&box->text().contains("/fixture/parent/.gitdock-restore-fixture");
            }else unexpected=true;
            box->reject();
        });
        timer.start();window.result(response);timer.stop();
        QVERIFY(noticed&&!unexpected);QVERIFY(!window.active_&&!window.pending_);QCOMPARE(window.generation_,quint64(18));
        // An ordinary stale preview retains the old cancellation behavior.
        q->set_execute(false);request.set_request_id(42);response.set_request_id(42);*v->mutable_query()=*q;
        window.active_=MainWindow::Job{MainWindow::Kind::DurableRestoreTarget,request};noticed=false;
        timer.start();window.result(response);timer.stop();
        QVERIFY(!noticed&&!unexpected);QVERIFY(!window.active_&&!window.pending_);
    }
    void sameGenerationCanceledUntrackBackupDisplaysReceiptWithoutChallenge(){
        using namespace gitdock::v1;
        MainWindow window;window.show();window.hasRepo_=true;window.repo_.set_tree_id("fixture-tree");
        window.pages_->setCurrentWidget(window.historyPage_);
        const std::string plan(32,'p');
        window.ordinaryUntrackReview_.set_tree_id("fixture-tree");window.ordinaryUntrackReview_.set_plan_id(plan);
        Request request;request.set_request_id(71);request.set_generation(22);
        auto *q=request.mutable_ordinary_untrack_backup();q->set_tree_id("fixture-tree");q->set_plan_id(plan);
        q->set_vault_directory("/fixture/vault");q->set_explicitly_create_backup(true);q->set_explicitly_recheck_selected(true);
        window.generation_=22;window.active_=MainWindow::Job{MainWindow::Kind::OrdinaryUntrackBackup,request};window.cancelSent_=true;
        Response response;response.set_request_id(71);response.set_generation(22);
        auto *v=response.mutable_ordinary_untrack_backup();v->set_tree_id(q->tree_id());v->set_plan_id(plan);v->set_vault_directory(q->vault_directory());
        v->set_receipt_digest(std::string(32,'r'));v->set_backup_digest(std::string(32,'b'));v->set_challenge(std::string(32,'c'));v->set_independently_verified(true);
        bool receipt=false,challengeDialog=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            if(auto *box=qobject_cast<QMessageBox*>(dialog)){
                if(identifiedMessage(box,"detachedMutationReceipt",QStringLiteral("原写入任务结果"))&&box->icon()==QMessageBox::Information&&box->button(QMessageBox::Close))
                    receipt=box->text().contains("/fixture/vault")&&box->text().contains(QStringLiteral("没有重新授权"));
            }
            if(dialog->findChild<QPushButton*>("ordinaryUntrackConfirmRun"))challengeDialog=true;
            dialog->reject();
        });
        timer.start();window.result(response);timer.stop();
        QVERIFY(receipt&&!challengeDialog);QVERIFY(!window.active_&&!window.pending_&&!window.cancelSent_);
        QVERIFY(window.ordinaryUntrackReview_.plan_id().empty()&&window.ordinaryUntrackBackup_.challenge().empty()&&!window.ordinaryUntrackConfirmed_);
        QCOMPARE(window.generation_,quint64(22));
    }
    void ordinaryUnstageLinesPinnedOrRefusedActualDialog(){
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write("focus.txt","first head\nkeep middle\nsecond head\n"));QVERIFY(git({"commit","-qam","line fixture HEAD"}));
        QVERIFY(write("focus.txt","first staged\nkeep middle\nsecond staged\n"));QVERIFY(git({"add","focus.txt"}));
        QVERIFY(write("focus.txt","independent work\nkeep middle\nsecond live\n"));
        QVERIFY(write("candidate-seed","first head\nkeep middle\nsecond staged\n",true));QVERIFY(git({"hash-object","-w","candidate-seed"}));QVERIFY(QFile::remove(QDir(root_).filePath("candidate-seed")));
        QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool submitted=false,reviewed=false,backupOk=false,completed=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageLinesPreviewRun")){
                d->findChild<QLineEdit*>("ordinaryUnstageLinesPath")->setText("focus.txt");d->findChild<QCheckBox*>("ordinaryUnstageLinesRawConsent")->setChecked(true);
                submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageLinesBuildRun")){
                auto *table=d->findChild<QTableWidget*>("ordinaryUnstageLinesRows");if(!table){d->reject();return;}
                for(int i=0;i<table->rowCount();++i)if(table->item(i,2)->text()=="1")table->selectionModel()->select(table->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);
                if(!run->isEnabled()){d->reject();return;}run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageLinesBackupRun")){
                reviewed=true;d->findChild<QLineEdit*>("ordinaryUnstageLinesVault")->setText(QFileInfo(vault.path()).canonicalFilePath());
                d->findChild<QCheckBox*>("ordinaryUnstageLinesBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageLinesConfirmRun")){
                backupOk=window.ordinaryUnstageLinesBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(window.ordinaryUnstageLinesBackup_.backup_relative_path()))).isFile();
                d->findChild<QCheckBox*>("ordinaryUnstageLinesFinalConsent")->setChecked(true);run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(box->objectName()=="ordinaryUnstageLinesFinalConfirm"){box->button(QMessageBox::Yes)->click();return;}}
            if(auto *status=d->findChild<QLabel*>("ordinaryUnstageLinesResult")){
                completed=status->text().contains(QStringLiteral("发布读回：已核验"))&&status->text().contains(QStringLiteral("工作文件保留：已核验"));d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ordinaryUnstageLines_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!window.active_,45000);timer.stop();
        if(reviewed){QVERIFY(backupOk&&completed);QVERIFY(read(".git/index")!=before);QVERIFY(window.ordinaryUnstageLinesReview_.selected_rows()==2&&window.ordinaryUnstageLinesReview_.unselected_rows()==2);}
        else{QVERIFY(window.status_->text().contains(QStringLiteral("不受支持")));QCOMPARE(read(".git/index"),before);}
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&completed);
        QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }

    void ordinaryConflictIndexActualReadyStageOrRefusedDialog(){
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write("f.bin",QByteArray("base\0blob",9)));QVERIFY(git({"add","f.bin"}));QVERIFY(git({"commit","-qm","binary base"}));
        QVERIFY(git({"switch","-c","index-replay"}));const QByteArray replay("replay\0entire",13);QVERIFY(write("f.bin",replay));QVERIFY(git({"commit","-qam","binary replay"}));
        QVERIFY(git({"switch","main"}));QVERIFY(write("f.bin",QByteArray("target\0whole",12)));QVERIFY(git({"commit","-qam","binary target"}));
        QVERIFY(git({"switch","index-replay"}));QVERIFY(!git({"rebase","--merge","main"}));
        // Explicit external completion in the generated fixture: the
        // production operation may publish only the exact index, not bytes.
        QVERIFY(write("f.bin",replay));
        const auto index=read(".git/index"),head=read(".git/HEAD"),original=read(".git/refs/heads/index-replay"),marker=read(".git/rebase-merge/stopped-sha"),config=read(".git/config");
        QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow w;w.show();w.activateWindow();w.gitPath_=git_;w.pendingOpen_=root_;
        int step=0;bool reviewed=false,backed=false,complete=false,keptRecoveryPage=true,refused=false;
        QString problem;QElapsedTimer deadline;QPointer<QDialog> acted;
        auto fail=[&](const QString &why){if(problem.isEmpty())problem=why+"; "+fixtureModalState(w,step);unwindFixtureModals();};
        connect(&w.core_,&CoreClient::response,&w,[&](const gitdock::v1::Response &r){if(step==5&&r.has_failure()&&r.failure().code()==gitdock::v1::UNSUPPORTED)refused=true;});
        QTimer timer;timer.setInterval(20);connect(&timer,&QTimer::timeout,&w,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>50000)fail("ordinary conflict-index modal watchdog");
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            auto post=[&](QObject *o,const char *slot){if(!postModal(o,slot))fail("cannot queue actual conflict action");};
            auto click=[&](QPushButton *b){if(!b||!b->isEnabled()){fail("required exact conflict control disabled");return;}post(b,"click");};
            if(step==0){if(auto *view=d->findChild<QPushButton*>("recoveryLiveView")){step=1;click(view);return;}}
            if(step==1){if(auto *rows=d->findChild<QTableWidget*>("recoveryLiveRows")){
                keptRecoveryPage&=w.pages_->currentWidget()==w.recoveryPage_;int row=-1;for(int i=0;i<rows->rowCount();++i)if(rows->item(i,0)&&rows->item(i,0)->text()=="f.bin"){row=i;break;}
                if(row<0){fail("exact binary conflict path absent");return;}rows->setCurrentCell(row,0);step=2;click(d->findChild<QPushButton*>("recoveryLiveWhole"));return;
            }}
            if(step==2){if(auto *pick=d->findChild<QComboBox*>("binaryConflictChoice")){
                const int at=pick->findData(gitdock::v1::BINARY_CONFLICT_STAGE3);if(at<0){fail("actual stage3 choice absent");return;}
                pick->setCurrentIndex(at);step=3;click(d->findChild<QPushButton*>("binaryConflictRun"));return;
            }}
            if(step==3){if(auto *run=d->findChild<QPushButton*>("binaryConflictActualIndex")){
                auto *selected=d->findChild<QLabel*>("binaryConflictSelected");if(!selected||!selected->text().contains("Stage 3")){fail("actual selected stage3 candidate not verified");return;}
                if(pinnedFixtureCaptureEnabled()){auto *stages=d->findChild<QTableWidget*>("binaryConflictStages");auto *status=d->findChild<QLabel*>("binaryConflictStatus");if(!stages||stages->rowCount()!=3||!status||!status->text().contains(QStringLiteral("私有原样候选已核验"))||read(".git/index")!=index||read("f.bin")!=replay||!captureCommonFixture(d,"GD-205-pinned-actual-whole-version-candidate")){fail("verified actual binary candidate capture failed");return;}}
                step=4;click(run);return;
            }}
            if(step==4){if(auto *box=qobject_cast<QMessageBox*>(d)){
                auto *yes=box->button(QMessageBox::Yes);auto *cancel=box->button(QMessageBox::Cancel);const auto text=box->text();
                if(!yes||!yes->isEnabled()||!cancel||box->defaultButton()!=cancel||box->icon()!=QMessageBox::Warning||
                    !text.contains("f.bin")||!text.contains(QStringLiteral("已在外部处理"))||!text.contains(QStringLiteral("先只读核对"))||!text.contains(QStringLiteral("不会写工作文件、创建对象、继续变基或提交"))){fail("wrong externally completed conflict trust question");return;}
                step=5;post(yes,"click");return;
            }}
            if(step==5){if(auto *run=d->findChild<QPushButton*>("ordinaryConflictIndexBackupRun")){
                keptRecoveryPage&=w.pages_->currentWidget()==w.recoveryPage_;reviewed=w.ordinaryConflictIndexReview_.live_exact()&&w.ordinaryConflictIndexReview_.candidate_verified();
                auto *dir=d->findChild<QLineEdit*>("ordinaryConflictIndexVault");auto *consent=d->findChild<QCheckBox*>("ordinaryConflictIndexBackupConsent");
                if(!reviewed||!dir||!consent){fail("real candidate/vault verification absent");return;}dir->setText(QFileInfo(vault.path()).canonicalFilePath());consent->setChecked(true);step=6;click(run);return;
            }}
            if(step==6){if(auto *run=d->findChild<QPushButton*>("ordinaryConflictIndexConfirmRun")){
                keptRecoveryPage&=w.pages_->currentWidget()==w.recoveryPage_;backed=w.ordinaryConflictIndexBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(w.ordinaryConflictIndexBackup_.backup_relative_path()))).isFile();
                auto *consent=d->findChild<QCheckBox*>("ordinaryConflictIndexConfirmConsent");if(!backed||!consent){fail("independent backup/final consent absent");return;}consent->setChecked(true);step=7;click(run);return;
            }}
            if(step==7){if(auto *status=d->findChild<QLabel*>("ordinaryConflictIndexStatus")){
                keptRecoveryPage&=w.pages_->currentWidget()==w.recoveryPage_;complete=status->text().contains(QStringLiteral("实际索引已解决并读回"))&&status->text().contains(QStringLiteral("未继续变基"));if(!complete){fail("actual terminal index proof absent");return;}
                if(pinnedFixtureCaptureEnabled()&&(!backed||read(".git/index")==index||read("f.bin")!=replay||read(".git/HEAD")!=head||read(".git/refs/heads/index-replay")!=original||read(".git/rebase-merge/stopped-sha")!=marker||read(".git/config")!=config||!captureCommonFixture(d,"GD-205-pinned-actual-binary-index-readback"))){fail("verified actual binary index result capture failed");return;}
                step=8;post(d,"reject");return;
            }}
            fail("unexpected conflict-index modal");
        });deadline.start();timer.start();w.core_.start();
        QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||((step==8||(step==5&&refused))&&w.hasRepo_&&!w.active_),qPrintable(fixtureModalState(w,step)),60000);timer.stop();
        QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(keptRecoveryPage);QCOMPARE(w.pages_->currentWidget(),w.recoveryPage_);
        if(reviewed){QVERIFY(backed&&complete);QVERIFY(read(".git/index")!=index);}
        else{QVERIFY(refused&&w.status_->text().contains(QStringLiteral("不支持")));QCOMPARE(read(".git/index"),index);}
#if defined(Q_OS_LINUX)
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&complete);
#endif
        QCOMPARE(read("f.bin"),replay);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/index-replay"),original);QCOMPARE(read(".git/rebase-merge/stopped-sha"),marker);QCOMPARE(read(".git/config"),config);
    }

    void ordinaryUnstagePinnedOrRefusedActualDialog(){
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write("focus.txt","staged unstage fixture\n"));QVERIFY(git({"add","focus.txt"}));
        QVERIFY(write("focus.txt","independent work fixture\n"));
        QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool submitted=false,reviewed=false,backupOk=false,completed=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageReviewRun")){
                d->findChild<QLineEdit*>("ordinaryUnstagePath")->setText("focus.txt");d->findChild<QCheckBox*>("ordinaryUnstageRawConsent")->setChecked(true);
                submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageBackupRun")){
                reviewed=true;d->findChild<QLineEdit*>("ordinaryUnstageVault")->setText(QFileInfo(vault.path()).canonicalFilePath());
                d->findChild<QCheckBox*>("ordinaryUnstageBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUnstageConfirmRun")){
                backupOk=window.ordinaryUnstageBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(window.ordinaryUnstageBackup_.backup_relative_path()))).isFile();
                d->findChild<QCheckBox*>("ordinaryUnstageFinalConsent")->setChecked(true);run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(box->objectName()=="ordinaryUnstageFinalConfirm"){box->button(QMessageBox::Yes)->click();return;}}
            if(auto *status=d->findChild<QLabel*>("ordinaryUnstageResult")){
                completed=status->text().contains(QStringLiteral("发布读回：已核验"))&&status->text().contains(QStringLiteral("工作文件保留：已核验"));d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ordinaryUnstage_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!window.active_,45000);timer.stop();
        if(reviewed){QVERIFY(backupOk&&completed);QVERIFY(read(".git/index")!=before);}
        else{QVERIFY(window.status_->text().contains(QStringLiteral("不受支持")));QCOMPARE(read(".git/index"),before);}
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&completed);
        QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }
#if defined(Q_OS_LINUX)
    void ordinaryStagePublicationPinnedOrRefused_data(){
        QTest::addColumn<QString>("format");QTest::addColumn<bool>("newBlob");
        for(auto f:{"sha1","sha256"}){
            QTest::newRow(f)<<QString::fromLatin1(f)<<false;
            QTest::newRow((QByteArray(f)+"-new").constData())<<QString::fromLatin1(f)<<true;
        }
    }
    void ordinaryStagePublicationPinnedOrRefused(){
        QFETCH(bool,newBlob);
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write("application.yml",""));QVERIFY(git({"add","--","application.yml"}));QVERIFY(git({"commit","-qm","empty selected"}));
        const QByteArray first5="export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: fixture-only\n";
        if(!newBlob){QVERIFY(write("existing-candidate",first5));QVERIFY(git({"hash-object","-w","--no-filters","existing-candidate"}));QVERIFY(QFile::remove(QDir(root_).filePath("existing-candidate")));}
        const QByteArray live=first5+"    debug: true\n    trace: true\n";QVERIFY(write("application.yml",live));
        QTemporaryDir vault;QVERIFY(vault.isValid());QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
        const auto before=read(".git/index"),other=read("focus.txt"),head=read(".git/HEAD"),branch=read(".git/refs/heads/main");
        MainWindow window;window.show();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.worktreeOpen_->isEnabled(),30000);
        window.worktreeOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        auto *files=window.worktreePane_->findChild<QTableView*>("worktreeTrackedFiles");auto *entry=window.worktreePane_->findChild<QPushButton*>("worktreeRawOnly");
        QVERIFY(files&&entry);files->selectRow(0);QTRY_VERIFY(entry->isEnabled());
        bool submitted=false,reviewed=false,backed=false,completed=false,valid=true;int prompts=0;
        QTimer timer;timer.setInterval(10);connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *box=qobject_cast<QMessageBox*>(d)){
                const auto name=box->objectName();
                if(name=="ordinaryStagePublicationNewBlobReviewConsent"){valid &= box->defaultButton()==box->button(QMessageBox::No);box->button(newBlob?QMessageBox::Yes:QMessageBox::No)->click();return;}
                if(name=="rawWorktreeConsent"||name=="ordinaryStageBuildConsent"||name=="ordinaryStageMaskedConsent"||name=="ordinaryStagePublicationReviewConsent"||name=="ordinaryStagePublicationFinalConfirm"){
                    ++prompts;valid &= box->defaultButton()==box->button(QMessageBox::Cancel);if(name=="ordinaryStagePublicationReviewConsent")submitted=true;box->button(QMessageBox::Yes)->click();return;
                }
            }
            if(auto *button=d->findChild<QPushButton*>("ordinaryStageCandidateOpen")){button->click();return;}
            if(auto *rows=d->findChild<QTableWidget*>("ordinaryStageSelectionRows")){
                auto *run=d->findChild<QPushButton*>("ordinaryStagePublicationReviewOpen");valid &= run&&rows->rowCount()==7;
                if(run&&rows->rowCount()==7){for(int i=0;i<5;i++)rows->selectionModel()->select(rows->model()->index(i,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);valid &= run->isEnabled();
                    if(pinnedFixtureCaptureEnabled()){valid &= rows->selectionModel()->selectedRows().size()==5&&rows->item(4,3)&&rows->item(4,3)->text().contains(QStringLiteral("敏感"))&&read(".git/index")==before&&read("application.yml")==live;if(valid)valid &= captureCommonFixture(d,"GD-022-pinned-actual-committed-row-selection");}run->click();return;}
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryStagePublicationBackupRun")){
                reviewed=true;valid &= read(".git/index")==before;
                auto *state=d->findChild<QLabel*>("ordinaryStagePublicationObjectState");valid &= state&&(state->text().contains(QStringLiteral("尚不存在"))==newBlob);
                d->findChild<QLineEdit*>("ordinaryStagePublicationVault")->setText(QFileInfo(vault.path()).canonicalFilePath());
                d->findChild<QCheckBox*>("ordinaryStagePublicationBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryStagePublicationConfirmRun")){
                backed=true;valid &= read(".git/index")==before;
                d->findChild<QCheckBox*>("ordinaryStagePublicationFinalConsent")->setChecked(true);
                if(newBlob){valid &= !run->isEnabled();d->findChild<QCheckBox*>("ordinaryStagePublicationNewBlobFinalConsent")->setChecked(true);}
                run->click();return;
            }
            if(auto *status=d->findChild<QLabel*>("ordinaryStagePublicationResult")){
                completed=status->text().contains(QStringLiteral("源索引读回：已核验"))&&status->text().contains(QStringLiteral("工作文件保留：已核验"));
                if(newBlob){auto *object=d->findChild<QLabel*>("ordinaryStagePublicationNewBlobResult");completed &= object&&object->text().contains(QStringLiteral("独立读回"));}
                if(pinnedFixtureCaptureEnabled()){valid &= completed&&reviewed&&backed&&read(".git/index")!=before&&read("application.yml")==live&&read("focus.txt")==other&&read(".git/HEAD")==head&&read(".git/refs/heads/main")==branch&&pinnedFixtureIndexBytes("application.yml")==first5;if(valid)valid &= captureCommonFixture(d,"GD-022-pinned-actual-committed-index-readback");}d->accept();return;
            }d->reject();
        });
        timer.start();entry->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!window.active_,180000);timer.stop();
        QVERIFY(valid);
        if(reviewed){QVERIFY(backed&&completed&&prompts==6);QVERIFY(read(".git/index")!=before);}
        else{QCOMPARE(read(".git/index"),before);QVERIFY(window.status_->text().contains(QStringLiteral("不符合"))||window.status_->text().contains(QStringLiteral("不支持")));}
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&completed);
        QCOMPARE(read("application.yml"),live);QCOMPARE(read("focus.txt"),other);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read(".git/refs/heads/main"),branch);
    }
#endif

    void ordinaryFileDeletePrivateProofBackupRecheckCancel(){
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write("focus.txt","staged exact selected\n"));QVERIFY(git({"add","focus.txt"}));
        const auto original=read("focus.txt"),index=read(".git/index"),head=read(".git/HEAD");QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool submitted=false,reviewed=false,backup=false,rechecked=false,canceled=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryFileDeleteReviewRun")){
                d->findChild<QLineEdit*>("ordinaryFileDeletePath")->setText("focus.txt");d->findChild<QCheckBox*>("ordinaryFileDeleteReadConsent")->setChecked(true);submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryFileDeleteBackupRun")){
                reviewed=w.ordinaryFileDeleteReview_.private_delete_verified()&&w.ordinaryFileDeleteReview_.raw_index_unchanged()&&!w.ordinaryFileDeleteReview_.execution_allowed()&&read("focus.txt")==original&&read(".git/index")==index;
                d->findChild<QLineEdit*>("ordinaryFileDeleteVault")->setText(QFileInfo(vault.path()).canonicalFilePath());d->findChild<QCheckBox*>("ordinaryFileDeleteBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryFileDeleteRecheckRun")){
                backup=w.ordinaryFileDeleteBackup_.independently_verified()&&w.ordinaryFileDeleteBackup_.private_delete_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(w.ordinaryFileDeleteBackup_.backup_relative_path()))).isFile();run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryFileDeleteFinalCancel")){
                auto *status=d->findChild<QLabel*>("ordinaryFileDeleteRecheckStatus");rechecked=status&&status->text().contains(QStringLiteral("均一致"))&&status->text().contains(QStringLiteral("未开放"));run->click();return;
            }
            if(d->objectName()=="ordinaryFileDeleteCanceled"){canceled=true;d->reject();return;}
            d->reject();
        });
        timer.start();w.ordinaryFileDelete_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!w.active_,45000);timer.stop();
        if(reviewed)QVERIFY(backup&&rechecked&&canceled);
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&backup&&rechecked&&canceled);
        QCOMPARE(read("focus.txt"),original);QCOMPARE(read(".git/index"),index);QCOMPARE(read(".git/HEAD"),head);
    }
    void ordinaryCleanRealReviewChangedAndCancel(){
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(write(".gitignore","*.ignored\n"));QVERIFY(git({"add",".gitignore"}));QVERIFY(git({"commit","-qm","ignore fixture"}));
        QVERIFY(QDir(root_).mkdir("scope"));QVERIFY(write("scope/original.tmp","original raw fixture"));QVERIFY(write("scope/ignored.ignored","ignored fixture"));
        const auto before=read(".git/index"),head=read(".git/HEAD");QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        bool submitted=false,reviewed=false,backup=false,changed=false,canceled=false,captured=true;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&w,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryCleanReviewRun")){
                d->findChild<QLineEdit*>("ordinaryCleanScope")->setText("scope");d->findChild<QCheckBox*>("ordinaryCleanReadConsent")->setChecked(true);submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryCleanBackupRun")){
                auto *rows=d->findChild<QTableWidget*>("ordinaryCleanRows");reviewed=rows&&rows->rowCount()==1&&rows->item(0,0)->text()=="scope/original.tmp";
                if(pinnedFixtureCaptureEnabled()){auto *status=d->findChild<QLabel*>("ordinaryCleanReviewStatus");captured &= reviewed&&status&&status->text().contains(QStringLiteral("清单只读；无删除入口"))&&read("scope/original.tmp")==QByteArray("original raw fixture")&&read("scope/ignored.ignored")==QByteArray("ignored fixture")&&read(".git/index")==before&&read(".git/HEAD")==head;if(captured)captured &= captureCommonFixture(d,"GD-029-pinned-actual-clean-candidate-review");}
                d->findChild<QLineEdit*>("ordinaryCleanVault")->setText(QFileInfo(vault.path()).canonicalFilePath());d->findChild<QCheckBox*>("ordinaryCleanBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryCleanRecheckRun")){
                backup=w.ordinaryCleanBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(w.ordinaryCleanBackup_.backup_relative_path()))).isFile();
                if(!QFile::remove(QDir(root_).filePath("scope/original.tmp"))||!write("scope/late.tmp","external late data")){d->reject();return;}
                run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryCleanFinalCancel")){
                auto *added=d->findChild<QTableWidget*>("ordinaryCleanAddedRows");auto *removed=d->findChild<QTableWidget*>("ordinaryCleanRemovedRows");
                changed=added&&removed&&added->rowCount()==1&&removed->rowCount()==1&&added->item(0,0)->text()=="scope/late.tmp"&&removed->item(0,0)->text()=="scope/original.tmp";
                if(pinnedFixtureCaptureEnabled()){auto *status=d->findChild<QLabel*>("ordinaryCleanRecheckStatus");captured &= changed&&backup&&status&&status->text().contains(QStringLiteral("不允许沿用旧确认"))&&read("scope/late.tmp")==QByteArray("external late data")&&!QFileInfo::exists(QDir(root_).filePath("scope/original.tmp"))&&read("scope/ignored.ignored")==QByteArray("ignored fixture")&&read(".git/index")==before&&read(".git/HEAD")==head;if(captured)captured &= captureCommonFixture(d,"GD-029-pinned-actual-changed-clean-review");}run->click();return;
            }
            if(d->objectName()=="ordinaryCleanCanceled"){canceled=true;d->reject();return;}
            d->reject();
        });
        timer.start();w.ordinaryClean_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!w.active_,45000);timer.stop();
        QVERIFY(captured);
        if(reviewed){QVERIFY(backup&&changed&&canceled);QCOMPARE(read("scope/late.tmp"),QByteArray("external late data"));QVERIFY(!QFileInfo::exists(QDir(root_).filePath("scope/original.tmp")));}
        else QCOMPARE(read("scope/original.tmp"),QByteArray("original raw fixture"));
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&backup&&changed&&canceled);
        QCOMPARE(read(".git/index"),before);QCOMPARE(read(".git/HEAD"),head);QCOMPARE(read("scope/ignored.ignored"),QByteArray("ignored fixture"));
    }
    void ordinaryUntrackPinnedOrRefusedActualDialog(){
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),work=read("focus.txt"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool submitted=false,reviewed=false,backupOk=false,completed=false,captured=true;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryUntrackReviewRun")){
                d->findChild<QLineEdit*>("ordinaryUntrackPath")->setText("focus.txt");d->findChild<QCheckBox*>("ordinaryUntrackRawConsent")->setChecked(true);
                submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUntrackBackupRun")){
                reviewed=true;
                if(pinnedFixtureCaptureEnabled()){const auto &v=window.ordinaryUntrackReview_;auto *status=d->findChild<QLabel*>("ordinaryUntrackReviewStatus");captured &= status&&status->text().contains(QStringLiteral("其余完整原始索引记录已核对"))&&v.path_key()=="focus.txt"&&v.candidate_verified()&&v.raw_equal_head_index_live()&&v.working_file_retained()&&v.entries_before()==v.entries_after()+1&&read(".git/index")==before&&read("focus.txt")==work;if(captured)captured &= captureCommonFixture(d,"GD-028-pinned-actual-index-removal-review");}
                d->findChild<QLineEdit*>("ordinaryUntrackVault")->setText(QFileInfo(vault.path()).canonicalFilePath());
                d->findChild<QCheckBox*>("ordinaryUntrackBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryUntrackConfirmRun")){
                backupOk=window.ordinaryUntrackBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(window.ordinaryUntrackBackup_.backup_relative_path()))).isFile();
                d->findChild<QCheckBox*>("ordinaryUntrackFinalConsent")->setChecked(true);run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(box->objectName()=="ordinaryUntrackFinalConfirm"){box->button(QMessageBox::Yes)->click();return;}}
            if(auto *status=d->findChild<QLabel*>("ordinaryUntrackResult")){
                completed=status->text().contains(QStringLiteral("发布读回：已核验"))&&status->text().contains(QStringLiteral("工作文件保留：已核验"));
                if(pinnedFixtureCaptureEnabled()){captured &= completed&&backupOk&&read(".git/index")!=before&&read("focus.txt")==work&&read(".git/refs/heads/main")==ref&&read(".git/HEAD")==head;if(captured)captured &= captureCommonFixture(d,"GD-028-pinned-actual-untrack-readback");}d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ordinaryUntrack_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!window.active_,45000);timer.stop();
        QVERIFY(captured);
        if(reviewed){QVERIFY(backupOk&&completed);QVERIFY(read(".git/index")!=before);}
        else{QVERIFY(window.status_->text().contains(QStringLiteral("不受支持")));QCOMPARE(read(".git/index"),before);}
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&completed);
        QCOMPARE(read("focus.txt"),work);QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }
    void ordinaryRestorePinnedOrRefusedActualDialog(){
        QVERIFY(git({"reset","--hard","HEAD"}));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QTemporaryDir vault;QVERIFY(vault.isValid());
#if defined(Q_OS_UNIX)
        QVERIFY(QFile::setPermissions(vault.path(),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner));
#endif
        const auto work=read("focus.txt");QVERIFY(QFile::remove(QDir(root_).filePath("focus.txt")));
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        const auto before=read(".git/index"),ref=read(".git/refs/heads/main"),head=read(".git/HEAD");
        bool submitted=false,reviewed=false,backupOk=false,completed=false,captured=true;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            if(auto *run=d->findChild<QPushButton*>("ordinaryRestoreReviewRun")){
                d->findChild<QLineEdit*>("ordinaryRestorePath")->setText("focus.txt");d->findChild<QCheckBox*>("ordinaryRestoreRawConsent")->setChecked(true);
                submitted=true;run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryRestoreBackupRun")){
                reviewed=true;
                if(pinnedFixtureCaptureEnabled()){const auto &v=window.ordinaryRestoreReview_;auto *status=d->findChild<QLabel*>("ordinaryRestoreReviewStatus");captured &= status&&status->text().contains(QStringLiteral("恢复字节来自当前索引对象"))&&v.path_key()=="focus.txt"&&v.target_missing()&&v.candidate_verified()&&v.entries_before()==v.entries_after()&&!QFileInfo::exists(QDir(root_).filePath("focus.txt"))&&read(".git/index")==before;if(captured)captured &= captureCommonFixture(d,"GD-026-pinned-actual-missing-file-review");}
                d->findChild<QLineEdit*>("ordinaryRestoreVault")->setText(QFileInfo(vault.path()).canonicalFilePath());
                d->findChild<QCheckBox*>("ordinaryRestoreBackupConsent")->setChecked(true);run->click();return;
            }
            if(auto *run=d->findChild<QPushButton*>("ordinaryRestoreConfirmRun")){
                backupOk=window.ordinaryRestoreBackup_.independently_verified()&&QFileInfo(QDir(vault.path()).filePath(QString::fromStdString(window.ordinaryRestoreBackup_.backup_relative_path()))).isFile();
                d->findChild<QCheckBox*>("ordinaryRestoreFinalConsent")->setChecked(true);run->click();return;
            }
            if(auto *box=qobject_cast<QMessageBox*>(d)){if(box->objectName()=="ordinaryRestoreFinalConfirm"){box->button(QMessageBox::Yes)->click();return;}}
            if(auto *status=d->findChild<QLabel*>("ordinaryRestoreResult")){
                completed=status->text().contains(QStringLiteral("发布读回：已核验"))&&status->text().contains(QStringLiteral("缺失文件恢复：已核验"));
                if(pinnedFixtureCaptureEnabled()){captured &= completed&&backupOk&&read(".git/index")==before&&read("focus.txt")==work&&read(".git/refs/heads/main")==ref&&read(".git/HEAD")==head;if(captured)captured &= captureCommonFixture(d,"GD-026-pinned-actual-restored-readback");}d->reject();return;
            }
            d->reject();
        });
        timer.start();window.ordinaryRestore_->click();QTRY_VERIFY_WITH_TIMEOUT(submitted&&!window.active_,45000);timer.stop();
        QVERIFY(captured);
        if(reviewed){QVERIFY(backupOk&&completed);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),work);}
        else{QVERIFY(!QFileInfo::exists(QDir(root_).filePath("focus.txt")));QCOMPARE(read(".git/index"),before);}
        if(qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QVERIFY(reviewed&&completed);
        QCOMPARE(read(".git/refs/heads/main"),ref);QCOMPARE(read(".git/HEAD"),head);
    }

    void stashRecordsExposeConventionalIndexParentWithoutApplying(){
        QVERIFY(write("untracked.txt","fixture loose\n"));QVERIFY(git({"stash","push","--include-untracked","-qm","fixture stash"}));
        const auto before=read(".git/index"),worktree=read("focus.txt");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        bool selected=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();auto *buttons=dialog->findChild<QDialogButtonBox*>();if(!table||!buttons){dialog->reject();return;}
            if(table->rowCount()==1&&table->columnCount()==5&&table->item(0,1)->text().contains("fixture stash")&&table->item(0,4)->text().contains("3")){
                table->selectRow(0);for(auto *button:buttons->buttons())if(button->text()=="第二父级（常规索引）"&&button->isEnabled()){selected=true;button->click();return;}
            }dialog->reject();
        });
        timer.start();window.stashList_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&selected&&!window.detailOid_.isEmpty(),30000);timer.stop();
        QVERIFY(window.detailOid_!=QString::fromStdString(window.repo_.head_oid()));
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),worktree);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("untracked.txt")));
    }

    void flow10SelectedRealStashPrivateConflictDialog_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QString("sha1");QTest::newRow("sha256")<<QString("sha256");}
    void flow10SelectedRealStashPrivateConflictDialog(){
        QFETCH(QString,format);QVERIFY(git({"reset","--hard","HEAD"}));QVERIFY(git({"branch","flow10-target"}));
        QVERIFY(write("focus.txt","stash staged\nkeep\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","stash working\nkeep\n"));
        QVERIFY(git({"stash","push","-qm","selected fixture stash"}));const auto stash=read(".git/refs/stash");
        QVERIFY(git({"switch","-q","flow10-target"}));QVERIFY(write("focus.txt","target conflict\nkeep\n"));QVERIFY(git({"commit","-qam","target"}));
        QVERIFY(git({"switch","-q","main"}));QVERIFY(write("focus.txt","independent live\n"));
        const auto index=read(".git/index"),live=read("focus.txt"),head=read(".git/refs/heads/main"),target=read(".git/refs/heads/flow10-target");
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=root_;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);
        QCOMPARE(QString::fromStdString(w.repo_.object_format()),format);
        bool selected=false,verified=false,captured=false;int phase=0;QString problem;QPointer<QDialog> acted;QElapsedTimer deadline;deadline.start();
        QTimer t;t.setInterval(10);connect(&t,&QTimer::timeout,&w,[&]{
            auto fail=[&](const QString &why){if(problem.isEmpty())problem=why+"; "+fixtureModalState(w,phase);unwindFixtureModals();};
            if(problem.isEmpty()&&deadline.elapsed()>45000)fail("FLOW10 modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
            if(auto *run=d->findChild<QPushButton*>("flow10PreviewRun")){
                auto *choices=d->findChild<QComboBox*>("flow10StashChoices");auto *branches=d->findChild<QComboBox*>("flow10TargetBranch");auto *consent=d->findChild<QCheckBox*>("flow10PrivateConsent");
                if(phase!=0||!choices||!branches||!consent){fail("actual stash selection missing");return;}
                choices->setCurrentIndex(choices->findData(QString::fromUtf8(stash).trimmed()));branches->setCurrentIndex(branches->findText("refs/heads/flow10-target"));consent->setChecked(true);
                if(!run->isEnabled()){fail("actual selected stash action disabled");return;}selected=true;phase=1;if(!postModal(run,"click"))fail("cannot queue selected private preview");return;
            }
            if(auto *close=d->findChild<QPushButton*>("flow10PreviewClose")){
                if(phase!=1){fail("unexpected duplicate stash result");return;}
                auto *rows=d->findChild<QTableWidget*>("flow10ConflictRows");auto *scope=d->findChild<QTableWidget*>("flow10StashPathRows");auto *status=d->findChild<QLabel*>("flow10PreviewStatus");
                if(rows&&scope&&status&&rows->rowCount()==1&&rows->columnCount()==4&&scope->rowCount()==1&&rows->item(0,0)&&rows->item(0,1)&&rows->item(0,2)&&rows->item(0,3)){
                    const auto base=rows->item(0,1)->text(),ours=rows->item(0,2)->text(),theirs=rows->item(0,3)->text();const int n=format=="sha256"?64:40;
                    verified=rows->item(0,0)->text()=="focus.txt"&&base.size()==n&&ours.size()==n&&theirs.size()==n&&base!=ours&&base!=theirs&&ours!=theirs&&status->text().contains(QStringLiteral("原生私有应用出现冲突"))&&status->text().contains(QStringLiteral("实际本地贮藏仍在"));
                }
                if(!verified){fail("actual conflict stage scope mismatch");return;}captured=captureCommonFixture(d,QStringLiteral("FLOW-10-%1-private-conflict").arg(format));if(!captured){fail("actual FLOW10 capture failed");return;}phase=2;if(!postModal(close,"click"))fail("cannot queue actual result close");return;
            }
            fail("unexpected FLOW10 modal");
        });
        t.start();QVERIFY(postModal(w.flow10Stash_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==2&&selected&&verified&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),55000);t.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(captured);
        QCOMPARE(read(".git/refs/stash"),stash);QCOMPARE(read(".git/index"),index);QCOMPARE(read("focus.txt"),live);QCOMPARE(read(".git/refs/heads/main"),head);QCOMPARE(read(".git/refs/heads/flow10-target"),target);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/MERGE_HEAD")));
    }

    void pinnedFlow08ActualDetachedAttachAndOccupancy_data(){
        QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QStringLiteral("sha1");QTest::newRow("sha256")<<QStringLiteral("sha256");
    }
    void pinnedFlow08ActualDetachedAttachAndOccupancy(){
#if !defined(Q_OS_LINUX)
        QSKIP("strict native atomic detached attach requires Linux");
#else
        if(!qEnvironmentVariableIsSet("GITDOCK_REQUIRE_PINNED_OWNED_TEST"))QSKIP("isolated build-pinned native fixture only");
        using namespace gitdock::v1;QFETCH(QString,format);root_+=QStringLiteral("-flow08");QVERIFY(QDir().mkdir(root_));QVERIFY(QFile::setPermissions(root_,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto source=root_;
        auto native=[&](const QString &dir,const QStringList &args,QByteArray *out=nullptr){QProcess p;auto env=QProcessEnvironment::systemEnvironment();for(const auto &n:env.keys())if(n.startsWith("GIT_",Qt::CaseInsensitive))env.remove(n);env.insert("GIT_CONFIG_NOSYSTEM","1");env.insert("GIT_CONFIG_GLOBAL",temp_.filePath("empty-global"));env.insert("GIT_OPTIONAL_LOCKS","0");env.insert("GIT_ALLOW_PROTOCOL","");env.insert("GIT_TERMINAL_PROMPT","0");env.insert("HOME",temp_.path());p.setProcessEnvironment(env);p.setWorkingDirectory(dir);p.start(git_,QStringList{"-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"}+args);if(!p.waitForFinished(20000)||p.exitStatus()!=QProcess::NormalExit||p.exitCode()!=0)return false;if(out)*out=p.readAllStandardOutput();return true;};
        auto gitBytes=[&](const QString &dir,const QStringList &args){QByteArray val;return native(dir,args,&val)?val:QByteArray{};};auto oid=[&](const QString &n){return QString::fromLatin1(gitBytes(source,{"rev-parse",n}).trimmed());};
        auto seal=[](const QString &dir){QMap<QString,QByteArray> state;QDirIterator it(dir,QDir::Files|QDir::Hidden|QDir::System,QDirIterator::Subdirectories);while(it.hasNext()){const auto p=it.next();QFile f(p);if(QFileInfo(p).isSymLink()||!f.open(QIODevice::ReadOnly)){state.clear();return state;}state.insert(QDir(dir).relativeFilePath(p),f.readAll());}return state;};
        auto fileBytes=[](const QString &p){QFile f(p);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        // Exact supported write profile: original tag/occupied read-only
        // scenario is separately tested below, not silently passed to writer.
        QVERIFY(native(source,{"init","-q","--template=","-b","main",QStringLiteral("--object-format=")+format}));QVERIFY(write("file.txt","base\n"));QVERIFY(native(source,{"add","file.txt"}));QVERIFY(native(source,{"commit","-qm","base"}));const auto base=oid("HEAD");QVERIFY(native(source,{"update-ref","--no-deref","HEAD",base}));
        QVERIFY(write("file.txt","detached first\n"));QVERIFY(native(source,{"add","file.txt"}));QVERIFY(native(source,{"commit","-qm","detached first"}));const auto first=oid("HEAD");QVERIFY(write("file.txt","detached second\n"));QVERIFY(native(source,{"add","file.txt"}));QVERIFY(native(source,{"commit","-qm","detached second"}));const auto tip=oid("HEAD");QVERIFY(first!=tip&&tip!=base&&!base.isEmpty());
        QVERIFY(write("file.txt","staged\n"));QVERIFY(native(source,{"add","file.txt"}));QVERIFY(write("file.txt","live\n"));QVERIFY(write("loose.txt","untracked\n"));QVERIFY(!QFileInfo::exists(QDir(source).filePath(".git/logs/HEAD")));const auto before=seal(source);QVERIFY(!before.isEmpty());
        QTemporaryDir external,vault;QVERIFY(external.isValid()&&vault.isValid());QVERIFY(QFile::setPermissions(external.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));QVERIFY(QFile::setPermissions(vault.path(),QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner));const auto parent=QFileInfo(external.path()).canonicalFilePath(),seed=QDir(parent).filePath("seed.gda"),full=QDir(parent).filePath("complete.gda");
        // Real source-bound seed GDA from independent normal core; it never
        // authorizes attach. Actual product UI separately selects/verifies it.
        DurableBackupExportResult proof;{
            CoreClient producer;Response reply;connect(&producer,&CoreClient::response,&producer,[&](const Response &r){reply=r;});producer.start();QTRY_VERIFY_WITH_TIMEOUT(producer.ready(),15000);Request hello;hello.set_request_id(1);hello.set_generation(1);hello.mutable_hello()->set_major(1);hello.mutable_hello()->set_git_executable(git_.toStdString());QVERIFY(producer.send(hello));QTRY_VERIFY_WITH_TIMEOUT(reply.has_hello(),15000);
            Request open;open.set_request_id(2);open.set_generation(2);open.mutable_open()->set_directory(source.toStdString());open.mutable_open()->set_trusted(true);QVERIFY(producer.send(open));QTRY_VERIFY_WITH_TIMEOUT(reply.has_repository(),30000);const auto repo=reply.repository();QCOMPARE(repo.head_oid(),tip.toStdString());QVERIFY(repo.head_ref().empty());
            Request plan;plan.set_request_id(3);plan.set_generation(3);auto *r=plan.mutable_reset_rehearsal();r->set_tree_id(repo.tree_id());r->set_head_oid(repo.head_oid());r->set_target_oid(repo.head_oid());QVERIFY(producer.send(plan));QTRY_VERIFY_WITH_TIMEOUT(reply.has_reset_rehearsal(),120000);
            Request save;save.set_request_id(4);save.set_generation(4);auto *q=save.mutable_durable_backup_export();q->set_tree_id(repo.tree_id());q->set_head_oid(repo.head_oid());q->set_target_oid(repo.head_oid());q->set_expected_lease(reply.reset_rehearsal().lease());q->set_destination_path(seed.toStdString());q->set_explicitly_selected(true);QVERIFY(producer.send(save));QTRY_VERIFY_WITH_TIMEOUT(reply.has_durable_backup_export(),120000);proof=reply.durable_backup_export();QVERIFY(proof.raw_index_verified()&&proof.logical_restore_verified()&&proof.source_match_at_readback());producer.closeSession();
        }QCOMPARE(seal(source),before);const auto seedBytes=fileBytes(seed);QVERIFY(seedBytes.startsWith("GDBA"));
        MainWindow w;w.show();w.gitPath_=git_;w.pendingOpen_=source;w.core_.start();QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);const auto tree=w.repo_.tree_id(),repoId=w.repo_.repo_id();QVERIFY(w.repo_.head_ref().empty());QCOMPARE(w.repo_.head_oid(),tip.toStdString());
        bool allOk=true;auto byText=[](QDialog *d,const QString &name){for(auto *b:d->findChildren<QPushButton*>())if(b->text()==name)return b;return static_cast<QPushButton*>(nullptr);};
        auto capture=[&](QWidget *d,const QString &name){if(!qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE")&&(d->width()<480||d->height()<260)){d->setMinimumSize(qMax(d->width(),640),qMax(d->height(),300));d->resize(d->minimumSize());}return captureCommonFixture(d,name);};
        auto run=[&](QObject *entry,int &phase,int done,const QString &name,auto handler){QString problem;QElapsedTimer deadline;deadline.start();QTimer timer,watchdog;timer.setInterval(15);watchdog.setSingleShot(true);
            auto fail=[&](const QString &why){if(problem.isEmpty()){problem=name+": "+why+"; "+fixtureModalState(w,phase);qWarning().noquote()<<problem;}allOk=false;unwindFixtureModals();};auto click=[&](QAbstractButton *b){if(!b||!b->isEnabled()||!postModal(b,"click"))fail("required actual control absent/disabled");};auto step=[&](int next,const char *action){qInfo().noquote()<<"FLOW08"<<name<<phase<<action;phase=next;};
            connect(&watchdog,&QTimer::timeout,&w,[&]{fail("independent modal watchdog");});connect(&timer,&QTimer::timeout,&w,[&]{if(problem.isEmpty()&&deadline.elapsed()>120000)fail("modal watchdog");if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(d)handler(d,fail,click,step);});timer.start();watchdog.start(125000);QVERIFY(postModal(entry,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==done&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(w,phase)),135000);timer.stop();watchdog.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(allOk);};
        int phase=0;FixtureFileChooser seedPicker,vaultPicker;QPointer<QFileDialog> savePicker;QElapsedTimer saveWait;bool saveQueued=false;QByteArray fullBytes;auto *entry=w.findChild<QPushButton*>("ordinaryDetachedPreserve");QVERIFY(entry&&entry->isEnabled());
        run(entry,phase,9,"actual detached backup and attach",[&](QDialog*d,auto fail,auto click,auto step){
            if(phase==0){auto *name=d->findChild<QLineEdit*>("ordinaryDetachedName");auto *leave=d->findChild<QCheckBox*>("ordinaryDetachedLeaveBlocked");auto *remote=d->findChild<QCheckBox*>("ordinaryDetachedRemoteBlocked");auto *go=d->findChild<QPushButton*>("ordinaryDetachedBackup");if(name&&leave&&remote&&go){if(leave->isEnabled()||remote->isEnabled()||go->isEnabled()){fail("actual unsafe leave or publication exposed");return;}name->setText("rescue");step(1,"select existing actual seed");click(byText(d,QStringLiteral("选择已有 GDA")));return;}}
            if(phase==1){auto *f=qobject_cast<QFileDialog*>(d);if(f){if(!seedPicker.drive(f,seed,false,&w,[step]{step(2,"exact existing seed accepted");},[fail]{fail("seed identity changed");}))fail("actual seed chooser failed");return;}}
            if(phase==2){auto *seedField=d->findChild<QLineEdit*>("ordinaryDetachedSeed");auto *manifest=d->findChild<QLineEdit*>("ordinaryDetachedManifest");auto *sha=d->findChild<QLineEdit*>("ordinaryDetachedArchive");if(seedField&&manifest&&sha){if(seedField->text()!=seed||!seedField->isReadOnly()){fail("actual selected seed mismatch");return;}manifest->setText(QString::fromStdString(proof.manifest_digest()));sha->setText(QString::fromStdString(proof.archive_sha256()));step(3,"select distinct new complete backup");click(byText(d,QStringLiteral("选择新文件")));return;}}
            if(phase==3){if(auto *f=qobject_cast<QFileDialog*>(d)){if(f->acceptMode()!=QFileDialog::AcceptSave||QFileInfo::exists(full)){fail("actual new archive chooser scope");return;}if(savePicker!=f){savePicker=f;saveWait.start();saveQueued=false;f->setDirectory(parent);f->selectFile(QFileInfo(full).fileName());connect(f,&QDialog::accepted,&w,[&,f,fail,step]{if(f->selectedFiles()!=QStringList{full}||QFileInfo::exists(full)){fail("new archive path mismatch");return;}step(4,"new archive exact filename accepted");});return;}if(saveWait.elapsed()>10000){fail("new archive picker watchdog");return;}if(saveQueued||f->selectedFiles()!=QStringList{full})return;auto *buttons=f->findChild<QDialogButtonBox*>();if(buttons)for(auto *b:buttons->buttons())if(buttons->buttonRole(b)==QDialogButtonBox::AcceptRole&&b->isEnabled()){saveQueued=true;click(b);return;}return;}}
            if(phase==4){auto *dest=d->findChild<QLineEdit*>("ordinaryDetachedDestination");auto *go=d->findChild<QPushButton*>("ordinaryDetachedBackup");if(dest&&go){if(dest->text()!=full||!dest->isReadOnly()||!go->isEnabled()||seal(source)!=before||QFileInfo::exists(full)||!capture(d,"GD-215-actual-detached-preserve-proof-selected")){fail("actual preservation draft mismatch");return;}step(5,"actual complete backup, not attach");click(go);return;}}
            if(phase==5){auto *go=d->findChild<QPushButton*>("ordinaryDetachedAfterBackup");if(go){QString labels;for(auto *l:d->findChildren<QLabel*>())labels+=l->text();fullBytes=fileBytes(full);if(!go->isEnabled()||!labels.contains(tip)||!labels.contains(base)||!labels.contains(QStringLiteral("实际未归属提交：2"))||!fullBytes.startsWith("GDBA")||seal(source)!=before||fileBytes(seed)!=seedBytes||!capture(d,"GD-215-actual-complete-detached-backup")){fail("actual complete detached backup readback");return;}step(6,"pick separate task store");click(go);return;}}
            if(phase==6){auto *f=qobject_cast<QFileDialog*>(d);if(f){if(!vaultPicker.drive(f,vault.path(),true,&w,[step]{step(7,"exact task store accepted");},[fail]{fail("vault selection mismatch");}))fail("vault chooser failed");return;}}
            if(phase==7&&d->objectName()=="ordinaryDetachedFinalConfirm"){auto *m=qobject_cast<QMessageBox*>(d);if(!m||m->defaultButton()!=m->button(QMessageBox::No)||!m->text().contains(QStringLiteral("实际未归属提交 2"))||!m->text().contains("refs/heads/rescue")||!m->text().contains(tip)||seal(source)!=before||fileBytes(full)!=fullBytes||!capture(d,"GD-215-actual-atomic-attach-confirmation")){fail("actual atomic attach review");return;}step(8,"explicit native atomic attach");click(m->button(QMessageBox::Yes));return;}
            if(phase==8&&d->windowTitle()==QStringLiteral("保留分离提交 · 实际回读")){auto *m=qobject_cast<QMessageBox*>(d);auto actual=seal(source),expected=before;expected[".git/HEAD"]="ref: refs/heads/rescue\n";expected[".git/refs/heads/rescue"]=tip.toLatin1()+"\n";if(!m||!m->text().contains(QStringLiteral("已创建并附接"))||!m->text().contains(tip)||actual!=expected||fileBytes(full)!=fullBytes||!capture(d,"GD-215-actual-attached-readback")){fail("actual source ref-only attach proof mismatch");return;}step(9,"actual result close and reopen");click(m->button(QMessageBox::Close));return;}
        });
        // Result must close; the fresh same physical repository now attaches
        // exactly the original tip. A submitted request alone is not success.
        QTRY_VERIFY2_WITH_TIMEOUT(allOk&&phase==9&&w.hasRepo_&&!w.active_&&!QApplication::activeModalWidget()&&w.repo_.head_ref()=="refs/heads/rescue",qPrintable(fixtureModalState(w,phase)),30000);
        QCOMPARE(w.repo_.head_oid(),tip.toStdString());QCOMPARE(w.repo_.tree_id(),tree);QCOMPARE(oid("refs/heads/main"),base);QCOMPARE(read(".git/index"),before.value(".git/index"));QCOMPARE(read("file.txt"),before.value("file.txt"));QCOMPARE(read("loose.txt"),before.value("loose.txt"));QCOMPARE(fileBytes(seed),seedBytes);QCOMPARE(fileBytes(full),fullBytes);
        // Add distinct generated branch occupancy only AFTER strict writer
        // completed. It would be a forbidden writer input before attach.
        const auto linked=QDir(parent).filePath("occupied");QVERIFY(native(source,{"worktree","add","-qb","occupied",linked,base}));QVERIFY(native(source,{"branch","merged",base}));QVERIFY(native(source,{"update-ref","refs/remotes/origin/merged",base}));const auto linkedBefore=seal(linked),postAttach=seal(source);QVERIFY(!linkedBefore.isEmpty()&&!postAttach.isEmpty());
        w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);QCOMPARE(w.repo_.head_ref(),std::string("refs/heads/rescue"));QCOMPARE(w.repo_.repo_id(),repoId);auto *protection=w.findChild<QPushButton*>("branchProtectionButton");QVERIFY(protection&&protection->isEnabled());
        phase=0;run(protection,phase,3,"merged local branch private deletion rehearsal",[&](QDialog*d,auto fail,auto click,auto step){
            if(phase==0&&d->windowTitle()==QStringLiteral("删除本地分支预演")){auto *pick=d->findChild<QComboBox*>("branchProtectionSelection");if(!pick||pick->findText("refs/heads/merged")<0){fail("actual merged local branch missing");return;}pick->setCurrentText("refs/heads/merged");step(1,"selected local branch");click(byText(d,QStringLiteral("检查分支保护条件")));return;}
            if(phase==1&&d->windowTitle()==QStringLiteral("分支保护条件与结果")){auto *state=d->findChild<QLabel*>("branchProtectionStatus");auto *go=byText(d,QStringLiteral("确认私有引用预演"));if(!state||!go||!go->isEnabled()||!state->text().contains(QStringLiteral("检查通过"))||seal(source)!=postAttach||!capture(d,"GD-216-actual-local-merged-delete-review")){fail("actual private delete readiness");return;}step(2,"confirm private ref-only rehearsal");click(go);return;}
            if(phase==2&&d->windowTitle()==QStringLiteral("分支保护条件与结果")){auto *state=d->findChild<QLabel*>("branchProtectionStatus");auto *buttons=d->findChild<QDialogButtonBox*>();if(!state||!state->text().contains(QStringLiteral("私有引用回读通过"))||!state->text().contains(QStringLiteral("保留 1 个远程跟踪引用"))||!buttons||seal(source)!=postAttach||!capture(d,"GD-216-actual-private-local-delete-readback")){fail("actual private delete proof");return;}step(3,"close private proof");click(buttons->button(QDialogButtonBox::Cancel));return;}
        });QVERIFY(allOk&&phase==3);QCOMPARE(seal(source),postAttach);
        // Actual source delete is explicitly independent fixture actor, not a
        // product general delete through a linked-worktree/remote profile.
        QVERIFY(native(source,{"branch","-d","merged"}));auto expected=postAttach;QVERIFY(expected.remove(".git/refs/heads/merged")==1);QCOMPARE(seal(source),expected);QCOMPARE(oid("refs/remotes/origin/merged"),base);QCOMPARE(seal(linked),linkedBefore);
        w.openTrusted(source);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_,30000);phase=0;
        run(w.flow08Review_,phase,3,"actual occupied branch route",[&](QDialog*d,auto fail,auto click,auto step){
            if(phase==0){auto *go=d->findChild<QPushButton*>("flow08ReviewRun");auto *branch=d->findChild<QComboBox*>("flow08InspectBranch");if(go&&branch){const int idx=branch->findText("refs/heads/occupied");if(idx<0){fail("occupied branch not observed");return;}branch->setCurrentIndex(idx);step(1,"actual occupied selection");click(go);return;}}
            if(phase==1){auto *go=d->findChild<QPushButton*>("flow08OpenOccupied");auto *rows=d->findChild<QTableWidget*>("flow08OccupiedRows");auto *commits=d->findChild<QTableWidget*>("flow08CommitRows");auto *status=d->findChild<QLabel*>("flow08BranchState");if(go&&rows&&commits&&status){if(commits->rowCount()!=0||rows->rowCount()!=1||rows->item(0,1)->text()!="refs/heads/occupied"||rows->item(0,2)->text()!=base||!status->text().contains(QStringLiteral("禁止删除"))||!capture(d,"GD-216-actual-occupied-delete-blocker")){fail("actual occupied blocker mismatch");return;}rows->selectRow(0);step(2,"actual occupied worktree entry");click(go);return;}}
            if(phase==2){auto *m=qobject_cast<QMessageBox*>(d);if(m&&m->windowTitle()==QStringLiteral("确认可信关联工作树")){if(m->defaultButton()!=m->button(QMessageBox::Cancel)||!m->text().contains(linked)||!m->text().contains(QStringLiteral("不会切换分支、删除或改变文件"))){fail("actual trusted worktree selector mismatch");return;}step(3,"explicit registered tree read");click(m->button(QMessageBox::Yes));return;}}
        });QVERIFY(allOk&&phase==3);QTRY_VERIFY_WITH_TIMEOUT(w.hasRepo_&&!w.active_&&w.repo_.head_ref()=="refs/heads/occupied",30000);QVERIFY(w.repo_.tree_id()!=tree&&w.repo_.repo_id()==repoId);QCOMPARE(w.repo_.head_oid(),base.toStdString());phase=0;
        run(w.worktreeList_,phase,1,"actual registered worktree list",[&](QDialog*d,auto fail,auto click,auto step){if(phase==0&&d->windowTitle()==QStringLiteral("本地关联工作树（只读）")){auto *rows=d->findChild<QTableWidget*>();auto *buttons=d->findChild<QDialogButtonBox*>();if(!rows||rows->rowCount()!=2||!buttons){fail("actual two registered trees absent");return;}bool main=false,other=false;for(int j=0;j<rows->rowCount();++j){const auto path=rows->item(j,0)->text(),branch=rows->item(j,1)->text(),head=rows->item(j,2)->toolTip();main|=path==source&&branch.contains("refs/heads/rescue")&&head==tip;other|=path==linked&&branch.contains("refs/heads/occupied")&&branch.contains(QStringLiteral("当前路径"))&&head==base;}if(!main||!other||!capture(d,"GD-052-actual-attached-and-occupied-trees")){fail("actual registered identity mismatch");return;}step(1,"close actual list");click(buttons->button(QDialogButtonBox::Close));return;}});
        QVERIFY(allOk&&phase==1);QCOMPARE(seal(source),expected);QCOMPARE(seal(linked),linkedBefore);QCOMPARE(fileBytes(seed),seedBytes);QCOMPARE(fileBytes(full),fullBytes);
#endif
    }

    void flow08DetachedReviewAndOccupiedNavigation_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QString("sha1");QTest::newRow("sha256")<<QString("sha256");}
    void flow08DetachedReviewAndOccupiedNavigation(){
        QFETCH(QString,format);QVERIFY(git({"reset","--hard","HEAD"}));
        const auto linked=temp_.filePath(QStringLiteral("flow08-occupied-%1").arg(fixture_));
        QVERIFY(git({"worktree","add","-qb","occupied",linked,"HEAD"}));QVERIFY(git({"tag","-a","flow-base","-m","fixture"}));
        QVERIFY(git({"checkout","--detach","flow-base"}));QVERIFY(write("focus.txt","detached first\n"));QVERIFY(git({"commit","-qam","first"}));
        const auto first=QString::fromUtf8(read(".git/HEAD")).trimmed();QVERIFY(write("focus.txt","detached second\n"));QVERIFY(git({"commit","-qam","second"}));
        const auto tip=QString::fromUtf8(read(".git/HEAD")).trimmed();const auto oldIndex=read(".git/index"),oldHead=read(".git/HEAD");
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);QVERIFY(window.repo_.head_ref().empty());
        const auto scopeA=window.core_.taskAudit().currentTree();bool submitted=false,actual=false,captured=false,routed=false;int phase=0;
        const auto linkedCanonical=QFileInfo(linked).canonicalFilePath();QVERIFY(!linkedCanonical.isEmpty());
        MaintenanceCaptureDriver driver;QTimer t;t.setInterval(10);connect(&t,&QTimer::timeout,&window,[&]{
            auto *d=driver.next(window,phase);if(!d)return;
            if(phase==0){if(auto *run=d->findChild<QPushButton*>("flow08ReviewRun")){
                auto *name=d->findChild<QLineEdit*>("flow08PreserveName");auto *branch=d->findChild<QComboBox*>("flow08InspectBranch");if(!name||!branch){driver.fail(window,phase,"detached selection controls missing");return;}
                name->setText("rescue");const int at=branch->findText("refs/heads/occupied");if(at<0){driver.fail(window,phase,"occupied branch absent");return;}branch->setCurrentIndex(at);
                if(!run->isEnabled()){driver.fail(window,phase,"actual detached review unavailable");return;}submitted=true;phase=1;driver.post(window,phase,run,"click");return;
            }}
            if(phase==1){if(auto *run=d->findChild<QPushButton*>("flow08OpenOccupied")){
                auto *rows=d->findChild<QTableWidget*>("flow08CommitRows");auto *occupied=d->findChild<QTableWidget*>("flow08OccupiedRows");auto *status=d->findChild<QLabel*>("flow08BranchState");
                if(!rows||!occupied||!status||rows->rowCount()!=2||occupied->rowCount()!=1||!occupied->item(0,1)||occupied->item(0,1)->text()!="refs/heads/occupied"||!status->text().contains(QStringLiteral("禁止删除"))){driver.fail(window,phase,"exact occupied detached observation mismatch");return;}
                QSet<QString> ids;for(int i=0;i<rows->rowCount();++i){if(!rows->item(i,0)){driver.fail(window,phase,"missing immutable commit identity");return;}ids.insert(rows->item(i,0)->text());}
                actual=ids.contains(first)&&ids.contains(tip);if(!actual||!driver.capture(window,phase,d,QStringLiteral("FLOW-08-%1-review").arg(format))){if(driver.problem.isEmpty())driver.fail(window,phase,"detached identities mismatch");return;}captured=true;
                occupied->selectRow(0);if(!run->isEnabled()){driver.fail(window,phase,"actual selected worktree open disabled");return;}phase=2;driver.post(window,phase,run,"click");return;
            }}
            if(phase==2){if(auto *box=qobject_cast<QMessageBox*>(d)){
                auto *yes=box->button(QMessageBox::Yes);auto *cancel=box->button(QMessageBox::Cancel);const auto text=box->text();
                if(!yes||!yes->isEnabled()||!cancel||box->defaultButton()!=cancel||box->icon()!=QMessageBox::Warning||
                   !text.contains(QStringLiteral("只打开明确选中的登记路径"))||!text.contains(QStringLiteral("不会切换分支、删除或改变文件"))||
                   (!text.contains(linkedCanonical)&&!text.contains(linked))){driver.fail(window,phase,"wrong selected registered-worktree trust question");return;}
                routed=true;phase=3;driver.post(window,phase,yes,"click");return;
            }}
            driver.fail(window,phase,"unexpected detached worktree navigation modal");
        });
        driver.begin();t.start();QVERIFY(postModal(window.flow08Review_,"click"));
        QTRY_VERIFY2_WITH_TIMEOUT(!driver.problem.isEmpty()||(phase==3&&submitted&&actual&&routed&&!window.active_&&window.repo_.head_ref()=="refs/heads/occupied"),qPrintable(fixtureModalState(window,phase)),35000);t.stop();QVERIFY2(driver.problem.isEmpty(),qPrintable(driver.problem));
        QVERIFY(captured);QVERIFY(window.core_.taskAudit().currentTree()!=scopeA);QCOMPARE(read(".git/HEAD"),oldHead);QCOMPARE(read(".git/index"),oldIndex);
        QVERIFY(!QFileInfo::exists(QDir(root_).filePath(".git/refs/heads/rescue")));
    }

    void linkedStageFlow09ActualLockSwitchAndStaleAudit_data(){QTest::addColumn<QString>("format");QTest::newRow("sha1")<<QString("sha1");QTest::newRow("sha256")<<QString("sha256");}
    void linkedStageFlow09ActualLockSwitchAndStaleAudit(){
        QFETCH(QString,format);using namespace gitdock::v1;const bool extended=pinnedFixtureCaptureEnabled();
        const auto main=root_,a=temp_.filePath(QStringLiteral("flow09-a-%1").arg(fixture_)),b=temp_.filePath(QStringLiteral("flow09-b-%1").arg(fixture_));
        QVERIFY(git({"config","core.autocrlf","false"}));QVERIFY(git({"config","core.ignorecase","false"}));QVERIFY(git({"config","core.filemode","true"}));
        QVERIFY(git({"worktree","add","-qb","flow-a",a,"HEAD"}));QVERIFY(git({"worktree","add","-qb","flow-b",b,"HEAD"}));
        root_=a;QVERIFY(write("focus.txt","A index first\nkeep\nA index second\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","A live first\nkeep\nA live second\n"));
        root_=b;QVERIFY(write("focus.txt","B independent index\n"));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt","B independent live\n"));root_=main;
        auto bytes=[](const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray{};};
        MainWindow window;window.show();window.activateWindow();window.gitPath_=git_;window.pendingOpen_=main;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QCOMPARE(QString::fromStdString(window.repo_.object_format()),format);
        QString targetBranch,problem;int switchPhase=0;bool capturedInventory=false;QElapsedTimer switchDeadline;QTimer switchTimer;switchTimer.setInterval(10);
        connect(&switchTimer,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&switchDeadline.elapsed()>20000)problem="worktree switch watchdog: "+fixtureModalState(window,switchPhase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}
            auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](const QString& why){problem=why+"; "+fixtureModalState(window,switchPhase);unwindFixtureModals();};
            if(switchPhase==1){if(auto *box=qobject_cast<QMessageBox*>(d)){
                const auto target=targetBranch=="refs/heads/flow-a"?a:targetBranch=="refs/heads/flow-b"?b:QString();
                const auto canonicalTarget=QFileInfo(target).canonicalFilePath();
                if(target.isEmpty()||canonicalTarget.isEmpty()||!identifiedMessage(box,"registeredWorktreeTrustConsent",QStringLiteral("确认可信关联工作树"))||box->icon()!=QMessageBox::Warning||
                   (!box->text().contains(target)&&!box->text().contains(canonicalTarget))||
                   !box->text().contains(QStringLiteral("不会修改任何索引或分支"))||!box->button(QMessageBox::Cancel)||box->defaultButton()!=box->button(QMessageBox::Cancel)){
                    fail("unexpected selected worktree trust confirmation");return;}
                auto *yes=box->button(QMessageBox::Yes);if(!yes||!yes->isEnabled()){fail("missing related-worktree trust confirmation");return;}
                switchPhase=2;if(!postModal(yes,"click"))fail("cannot queue trust confirmation");return;}}
            if(switchPhase!=0)return;auto *table=d->findChild<QTableWidget*>();auto *run=d->findChild<QPushButton*>("openRegisteredWorktree");if(!table||!run)return;
            for(int i=0;i<table->rowCount();++i)if(table->item(i,1)&&table->item(i,1)->text().contains(targetBranch)){table->selectRow(i);if(!run->isEnabled()){fail("registered worktree action disabled");return;}
                if(extended&&!capturedInventory){bool exactA=false,exactB=false,exactMain=false;for(int j=0;j<table->rowCount();++j){auto *p=table->item(j,0);auto *branch=table->item(j,1);auto *oid=table->item(j,2);if(!p||!branch||!oid){fail("actual worktree row incomplete");return;}exactA|=p->text()==QFileInfo(a).canonicalFilePath()&&branch->text().contains("refs/heads/flow-a");exactB|=p->text()==QFileInfo(b).canonicalFilePath()&&branch->text().contains("refs/heads/flow-b");exactMain|=p->text()==QFileInfo(main).canonicalFilePath()&&branch->text().contains(QStringLiteral("当前路径"));}
                    if(table->rowCount()!=3||!exactA||!exactB||!exactMain||!captureCommonFixture(d,"GD-052-actual-three-registered-worktrees")){fail("exact separate registered worktrees capture");return;}capturedInventory=true;}
                switchPhase=1;if(!postModal(run,"click"))fail("cannot queue registered worktree open");return;}
            fail("exact registered target branch missing");
        });
        auto startSwitch=[&](QString branch){targetBranch=std::move(branch);switchPhase=0;switchDeadline.restart();switchTimer.start();return postModal(window.worktreeList_,"click");};
        QVERIFY(startSwitch("refs/heads/flow-a"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(!window.active_&&QString::fromStdString(window.repo_.head_ref())==targetBranch),qPrintable(fixtureModalState(window,switchPhase)),25000);switchTimer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        const auto treeA=window.repo_.tree_id();const auto scopeA=window.core_.taskAudit().currentTree();
        QVERIFY(!scopeA.isEmpty());QVERIFY(window.linkedStageGuard_->isEnabled());
        const auto aGit=QString::fromStdString(window.repo_.git_dir());const auto lockPath=QDir(aGit).filePath("index.lock");const auto aIndex=bytes(QDir(aGit).filePath("index")),aLive=bytes(QDir(a).filePath("focus.txt"));
        QFile foreign(lockPath);LinkedStagePreview actualPreview;bool submitted=false,selected=false,blocked=false,stale=false,captured=true,unsupported=false;int phase=0;QElapsedTimer deadline;
        connect(&window.core_,&CoreClient::response,&window,[&](const Response &r){if(r.has_linked_stage_preview())actualPreview=r.linked_stage_preview();
#if !defined(Q_OS_LINUX)
            if(phase==1&&r.has_failure()&&r.failure().code()==UNSUPPORTED){unsupported=true;phase=3;}
#endif
        });
        QTimer modal;modal.setInterval(10);connect(&modal,&QTimer::timeout,&window,[&]{
            if(problem.isEmpty()&&deadline.elapsed()>30000)problem="linked stage watchdog: "+fixtureModalState(window,phase);
            if(!problem.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d)return;
            auto fail=[&](QString why){problem=std::move(why)+"; "+fixtureModalState(window,phase);unwindFixtureModals();};
            if(phase==0||phase==6){if(auto *run=d->findChild<QPushButton*>("linkedStagePreviewRun")){
                auto *path=d->findChild<QLineEdit*>("linkedStagePath");auto *consent=d->findChild<QCheckBox*>("linkedStageRawConsent");if(!path||!consent){fail("missing linked preview input");return;}
                path->setText("focus.txt");consent->setChecked(true);if(!run->isEnabled()){fail("linked preview disabled");return;}submitted=true;phase=phase==0?1:7;if(!postModal(run,"click"))fail("cannot queue linked preview");return;}}
            if(phase==1||phase==7){if(auto *run=d->findChild<QPushButton*>("linkedStageRequestRun")){
                auto *table=d->findChild<QTableWidget*>("linkedStageRows");if(!table||table->rowCount()<2){fail("linked line table absent");return;}
                if(phase==7){
                    // Fresh actual selected pair, not the retired old token.
                    // The separate second changed line is intentionally not selected.
                    int picked=0;bool ix=false,live=false;table->clearSelection();
                    for(int j=0;j<table->rowCount();++j)if(table->item(j,2)&&table->item(j,2)->text()=="1"){table->selectionModel()->select(table->model()->index(j,0),QItemSelectionModel::Select|QItemSelectionModel::Rows);++picked;ix|=table->item(j,3)&&table->item(j,3)->text().contains("A external staged change");live|=table->item(j,3)&&table->item(j,3)->text().contains("A external live change");}
                    if(picked!=2||table->rowCount()!=4||!ix||!live||!run->isEnabled()||!captureCommonFixture(d,"GD-022-actual-fresh-linked-row-pair-review")){fail("fresh actual selected row pair mismatch");return;}
                    phase=8;if(!postModal(run,"click"))fail("cannot queue fresh explicit blocked request");return;
                }
                table->selectRow(0);if(!run->isEnabled()){fail("selected linked row disabled");return;}
                captured=captureCommonFixture(d,QStringLiteral("FLOW-09-%1-preview").arg(format));if(!captured){fail(QStringLiteral("preview capture failed (actual %1x%2)").arg(d->width()).arg(d->height()));return;}
                if(!foreign.open(QIODevice::WriteOnly|QIODevice::NewOnly)||foreign.write("LOCK_PRIVATE_TOKEN")!=18||!foreign.flush()){fail("actual foreign index lock fixture failed");return;}
                selected=true;phase=2;if(!postModal(run,"click"))fail("cannot queue selected linked stage guard");return;}}
            if(phase==2||phase==4||phase==8){if(auto *text=d->findChild<QLabel*>("linkedStageBlockerText")){
                auto *close=d->findChild<QPushButton*>("linkedStageBlockerClose");if(!close||!close->isEnabled()||text->text().contains("LOCK_PRIVATE_TOKEN")){fail("missing/redaction-failed blocker");return;}
                if(phase==2){blocked=text->text().contains(QStringLiteral("不自动删除锁"));if(!blocked){fail("actual Busy blocker wording absent");return;}captured=captureCommonFixture(d,QStringLiteral("FLOW-09-%1-blocker").arg(format));if(!captured){fail(QStringLiteral("blocker capture failed (actual %1x%2)").arg(d->width()).arg(d->height()));return;}phase=3;}
                else if(phase==4){stale=text->text().contains(QStringLiteral("选区已失效"));if(!stale){fail("actual stale blocker wording absent");return;}phase=5;}
                else{if(!text->text().contains(QStringLiteral("关联工作树暂存写入尚不支持"))){fail("fresh explicit request must remain refused");return;}phase=9;}
                if(!postModal(close,"click"))fail("cannot queue blocker close");return;}}
        });
        deadline.start();modal.start();QVERIFY(postModal(window.linkedStageGuard_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==3&&!window.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(window,phase)),35000);modal.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));QVERIFY(submitted);
#if !defined(Q_OS_LINUX)
        QVERIFY(unsupported&&!selected&&!blocked&&!foreign.isOpen());QCOMPARE(bytes(QDir(aGit).filePath("index")),aIndex);return;
#else
        QVERIFY2(selected&&blocked&&captured&&foreign.isOpen(),qPrintable(QStringLiteral("selected=%1 blocked=%2 captured=%3 foreign=%4 %5").arg(selected).arg(blocked).arg(captured).arg(foreign.isOpen()).arg(fixtureModalState(window,phase))));QCOMPARE(bytes(lockPath),QByteArray("LOCK_PRIVATE_TOKEN"));QCOMPARE(bytes(QDir(aGit).filePath("index")),aIndex);QCOMPARE(bytes(QDir(a).filePath("focus.txt")),aLive);
        QVERIFY(actualPreview.total_rows()>1);
        const auto originalPreview=actualPreview;
        // Separate real TaskAudit entry rechecks actual selected A occupancy;
        // never treat a file as evidence of a live owner or remove the lock.
        auto *auditButton=window.findChild<QPushButton*>("taskAuditButton");QVERIFY(auditButton);
        auto auditDialog=[&](const TaskAudit::Record &record,bool recheck,bool lockPresent,const QString &name){
            int state=0;QString issue;QElapsedTimer elapsed;elapsed.start();QTimer timer,watchdog;timer.setInterval(15);watchdog.setSingleShot(true);QPointer<QDialog> acted;
            auto fail=[&](const QString &why){if(issue.isEmpty()){issue=why+"; "+fixtureModalState(window,state);qWarning().noquote()<<issue;}unwindFixtureModals();};
            connect(&watchdog,&QTimer::timeout,&window,[&]{fail("audit fixture watchdog");});
            connect(&timer,&QTimer::timeout,&window,[&]{if(issue.isEmpty()&&elapsed.elapsed()>30000)fail("audit modal watchdog");if(!issue.isEmpty()){unwindFixtureModals();return;}auto *d=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!d||acted==d)return;acted=d;
                if(state==0){auto *rows=d->findChild<QTableWidget*>("taskAuditTable");if(!rows){fail("actual audit table absent");return;}bool found=false;for(int j=0;j<rows->rowCount()&&!found;++j){rows->selectRow(j);for(auto *l:d->findChildren<QLabel*>())if(l->text()==TaskAudit::redacted(record))found=true;}if(!found){fail("exact actual scoped task detail missing");return;}
                    if(!recheck){if(!captureCommonFixture(d,name)){fail("actual audit record capture");return;}state=2;if(!postModal(d,"reject"))fail("cannot close actual audit");return;}
                    for(auto *go:d->findChildren<QPushButton*>())if(go->text()==QStringLiteral("检查当前工作树写入占用")){if(!go->isEnabled()){fail("actual same-tree occupancy disabled");return;}state=1;if(!postModal(go,"click"))fail("cannot queue actual occupancy");return;}fail("occupancy action absent");return;}
                if(state==1){auto *box=qobject_cast<QMessageBox*>(d);const auto text=box?box->text():QString{};if(!box||box->windowTitle()!=QStringLiteral("仓库写入占用")||text.contains("LOCK_PRIVATE_TOKEN")||(lockPresent?(!text.contains(QStringLiteral("无法据此判断持有进程"))||!text.contains(QStringLiteral("不删除锁文件"))):(!text.contains(QStringLiteral("未检测到索引锁"))||!text.contains(QStringLiteral("不会自动继续写入"))))){fail("actual occupancy scope/result mismatch");return;}
                    if(box->width()<480||box->height()<260){box->setMinimumSize(qMax(box->width(),640),qMax(box->height(),300));box->resize(box->minimumSize());}
                    if(!captureCommonFixture(box,name)){fail("actual occupancy capture");return;}state=2;auto *ok=box->button(QMessageBox::Ok);if(!ok||!postModal(ok,"click"))fail("cannot close actual occupancy");return;}
                fail("unexpected actual audit modal");
            });timer.start();watchdog.start(35000);QVERIFY(postModal(auditButton,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!issue.isEmpty()||(state==2&&!window.active_&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(window,state)),40000);timer.stop();watchdog.stop();QVERIFY2(issue.isEmpty(),qPrintable(issue));QCOMPARE(state,2);
        };
        auto auditRecord=[&](int error){TaskAudit::Record value;for(const auto &r:window.core_.taskAudit().records())if(r.tree==scopeA&&r.action==Request::kLinkedStageGuard&&r.error==error&&r.state==TaskAudit::Failed)value=r;return value;};
        if(extended){const auto record=auditRecord(BUSY);QVERIFY(!record.id.isEmpty());auditDialog(record,true,true,"GD-233-actual-selected-tree-lock-present");QCOMPARE(bytes(lockPath),QByteArray("LOCK_PRIVATE_TOKEN"));QCOMPARE(bytes(QDir(aGit).filePath("index")),aIndex);}

        gitdock::v1::Request old;auto *q=old.mutable_linked_stage_guard();q->set_tree_id(treeA);q->set_path_key(actualPreview.path_key());q->set_preview_id(actualPreview.preview_id());q->set_total_rows(actualPreview.total_rows());q->set_explicitly_request_stage(true);
        auto *e=q->add_selected();e->set_hunk(actualPreview.lines(0).hunk());e->set_added(actualPreview.lines(0).added());e->set_ordinal(actualPreview.lines(0).ordinal());
        QVERIFY(startSwitch("refs/heads/flow-b"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(!window.active_&&QString::fromStdString(window.repo_.head_ref())==targetBranch),qPrintable(fixtureModalState(window,switchPhase)),25000);switchTimer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        const auto treeB=window.repo_.tree_id();const auto scopeB=window.core_.taskAudit().currentTree();QVERIFY(treeA!=treeB&&scopeA!=scopeB);
        const auto bGit=QString::fromStdString(window.repo_.git_dir());const auto bIndex=bytes(QDir(bGit).filePath("index")),bLive=bytes(QDir(b).filePath("focus.txt"));
        window.loadStaged();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.stagedList_.tree_id()==treeB,30000);
        QCOMPARE(window.stagedList_.files_size(),1);QVERIFY(window.stagedList_.files(0).new_oid()!=actualPreview.index_oid());
        QCOMPARE(bytes(lockPath),QByteArray("LOCK_PRIVATE_TOKEN"));
        if(extended){window.workspaceNav_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.stagedList_.tree_id()==treeB,30000);QCOMPARE(window.stagedFiles_->rowCount(),1);window.stagedFiles_->setCurrentCell(0,0);window.stagedFiles_->selectRow(0);QVERIFY(window.stagedPreviewOpen_->isEnabled());window.stagedPreviewOpen_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&window.pages_->currentWidget()==window.previewPage_&&window.previewModel_.loaded()>0,30000);
            bool bText=false,aText=false;for(int r=0;r<window.previewModel_.rowCount();++r)for(int c=0;c<window.previewModel_.columnCount();++c){const auto text=window.previewModel_.index(r,c).data().toString();bText|=text.contains("B independent index");aText|=text.contains("A index");}QVERIFY(bText&&!aText);window.previewBack_->click();QCOMPARE(bytes(QDir(bGit).filePath("index")),bIndex);QCOMPARE(bytes(QDir(b).filePath("focus.txt")),bLive);}
        // Fixture process alone releases lock and changes selected A content.
        foreign.close();QVERIFY(QFile::remove(lockPath));root_=a;QVERIFY(write("focus.txt",extended?QByteArray("A external staged change\nkeep\nA changed second\n"):QByteArray("A external staged change\nkeep\n")));QVERIFY(git({"add","focus.txt"}));QVERIFY(write("focus.txt",extended?QByteArray("A external live change\nkeep\nA extra live\n"):QByteArray("A external live change\nkeep\n")));root_=main;
        const auto changedIndex=bytes(QDir(aGit).filePath("index")),changedLive=bytes(QDir(a).filePath("focus.txt"));QVERIFY(changedIndex!=aIndex);
        QVERIFY(startSwitch("refs/heads/flow-a"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(!window.active_&&window.repo_.tree_id()==treeA),qPrintable(fixtureModalState(window,switchPhase)),25000);switchTimer.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        phase=4;deadline.restart();modal.start();window.queue({MainWindow::Kind::LinkedStageGuard,std::move(old)});QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(!window.active_&&phase==5&&stale&&!QApplication::activeModalWidget()),qPrintable(fixtureModalState(window,phase)),35000);modal.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
        QCOMPARE(bytes(QDir(aGit).filePath("index")),changedIndex);QCOMPARE(bytes(QDir(a).filePath("focus.txt")),changedLive);QCOMPARE(bytes(QDir(bGit).filePath("index")),bIndex);QCOMPARE(bytes(QDir(b).filePath("focus.txt")),bLive);QVERIFY(!QFileInfo::exists(lockPath));
        bool auditA=false,auditB=false,auditStale=false;for(const auto &r:window.core_.taskAudit().records()){
            QVERIFY(!TaskAudit::redacted(r).contains("LOCK_PRIVATE_TOKEN"));
            if(r.tree==scopeA&&r.action==Request::kLinkedStageGuard&&r.error==BUSY&&r.state==TaskAudit::Failed)auditA=true;
            if(r.tree==scopeB&&r.action==Request::kStaged&&r.state==TaskAudit::Completed)auditB=true;
            if(r.tree==scopeA&&r.action==Request::kLinkedStageGuard&&r.error==STALE_CONTEXT&&r.state==TaskAudit::Failed)auditStale=true;
        }
        QVERIFY(auditA&&auditB&&auditStale);
        if(extended){
            QVERIFY(capturedInventory);const auto oldRecord=auditRecord(STALE_CONTEXT);QVERIFY(!oldRecord.id.isEmpty());auditDialog(oldRecord,true,false,"GD-233-actual-selected-tree-lock-released");
            // A fresh user-driven read/selected request remains unsupported, not
            // an automatic retry or a permission inferred from lock absence.
            phase=6;deadline.restart();modal.start();QVERIFY(postModal(window.linkedStageGuard_,"click"));QTRY_VERIFY2_WITH_TIMEOUT(!problem.isEmpty()||(phase==9&&!window.active_&&!QApplication::activeModalWidget()&&actualPreview.preview_id()!=originalPreview.preview_id()),qPrintable(fixtureModalState(window,phase)),35000);modal.stop();QVERIFY2(problem.isEmpty(),qPrintable(problem));
            QVERIFY(actualPreview.tree_id()==treeA&&actualPreview.index_oid()!=originalPreview.index_oid()&&actualPreview.raw_only()&&!actualPreview.execution_allowed()&&actualPreview.total_rows()==4);
            const auto refused=auditRecord(UNSUPPORTED);QVERIFY(!refused.id.isEmpty());auditDialog(oldRecord,false,false,"GD-231-actual-retired-selected-tree-task");
            QCOMPARE(bytes(QDir(aGit).filePath("index")),changedIndex);QCOMPARE(bytes(QDir(a).filePath("focus.txt")),changedLive);QCOMPARE(bytes(QDir(bGit).filePath("index")),bIndex);QCOMPARE(bytes(QDir(b).filePath("focus.txt")),bLive);QVERIFY(!QFileInfo::exists(lockPath));
        }
#endif
    }

    void worktreeInventoryShowsLockedRegistrationWithoutOpeningDirectory(){
        const auto path=temp_.filePath(QStringLiteral("linked fixture %1").arg(fixture_));
        QVERIFY(git({"worktree","add","-qb","linked",path,"HEAD"}));QVERIFY(git({"worktree","lock","--reason","fixture lock",path}));
        const auto before=read(".git/index"),worktree=read("focus.txt");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        bool found=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();if(table&&table->rowCount()==2&&table->columnCount()==5)
                for(int i=0;i<table->rowCount();++i)if(table->item(i,1)->text().contains("refs/heads/linked")&&table->item(i,3)->text().contains("fixture lock"))found=true;
            dialog->reject();
        });
        timer.start();window.worktreeList_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&found,30000);timer.stop();
        QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),worktree);QVERIFY(QFileInfo::exists(QDir(path).filePath(".git")));
    }

    void overviewAndGitlinksExposePinnedMetadataWithoutOpeningSubmodule(){
        const auto base=QString::fromUtf8(read(".git/refs/heads/main")).trimmed();QVERIFY(!base.isEmpty());
        QVERIFY(write(".gitmodules","[submodule \"fixture\"]\n path = modules/child\n url = https://fixture-private@example.invalid/child\n"));
        QVERIFY(git({"add","--",".gitmodules"}));QVERIFY(git({"update-index","--add","--cacheinfo",QString("160000,%1,modules/child").arg(base)}));
        QVERIFY(git({"commit","-qm","gitlink fixture"}));const auto before=read(".git/index");
        MainWindow window;window.show();window.activateWindow();window.resize(960,640);window.gitPath_=git_;window.pendingOpen_=root_;
        window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        QVERIFY(window.findChild<QScrollArea*>("sidebarScroll"));QVERIFY(window.topStash_->isEnabled()&&window.topMerge_->isEnabled());
        window.repoOverview_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_,30000);
        QCOMPARE(window.pages_->currentWidget(),window.structurePage_);QVERIFY(window.structurePanel_);
        auto *overview=window.structurePanel_->findChild<QTableWidget*>("repositoryStructureRows");QVERIFY(overview);
        QCOMPARE(overview->rowCount(),8);QCOMPARE(overview->columnCount(),3);
        QCOMPARE(overview->item(5,0)->text(),QStringLiteral("对象格式"));QCOMPARE(overview->item(5,1)->text(),QStringLiteral("sha1"));
        bool links=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();
            if(table&&table->rowCount()==1&&table->columnCount()==2){links=table->item(0,0)->text()=="modules/child"&&table->item(0,1)->text()==base;}
            dialog->reject();
        });
        timer.start();window.submoduleList_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&links,30000);timer.stop();
        QCOMPARE(read(".git/index"),before);QVERIFY(!QFileInfo::exists(QDir(root_).filePath("modules/child/.git")));
    }
    void fileTreeOpensHistoricalPathLineageAndOrigin(){
        QVERIFY(write("focus.txt","head\nkeep\nnew\n"));QVERIFY(git({"add","--","focus.txt"}));QVERIFY(git({"commit","-qm","file second"}));
        QVERIFY(write("focus.txt","dirty fixture\n"));const auto before=read(".git/index");MainWindow window;window.show();window.activateWindow();
        window.gitPath_=git_;window.pendingOpen_=root_;window.core_.start();QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_&&!window.active_,30000);
        window.history_->selectRow(0);QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&!window.detailOid_.isEmpty(),30000);const auto tip=window.detailOid_;
        int stage=0;bool found=false;QTimer timer;timer.setInterval(10);
        connect(&timer,&QTimer::timeout,&window,[&]{
            auto *dialog=qobject_cast<QDialog*>(QApplication::activeModalWidget());if(!dialog)return;
            auto *table=dialog->findChild<QTableWidget*>();auto *buttons=dialog->findChild<QDialogButtonBox*>();if(!table||!buttons){dialog->reject();return;}
            auto click=[&](const QString &name){for(auto *button:buttons->buttons())if(button->text()==name&&button->isEnabled()){button->click();return true;}return false;};
            if(stage==0&&table->columnCount()==3&&table->rowCount()==1){++stage;table->selectRow(0);click("选中文件历史");return;}
            if(stage==1&&table->columnCount()==4&&table->rowCount()==2){++stage;found=table->item(0,0)->text()=="file second"&&table->item(1,0)->text()=="base";
                table->selectRow(1);click("打开历史提交");return;}
            dialog->reject();
        });
        timer.start();window.commitTree_->click();QTRY_VERIFY_WITH_TIMEOUT(!window.active_&&found&&window.detailOid_!=tip,30000);timer.stop();
        QCOMPARE(stage,2);QCOMPARE(read(".git/index"),before);QCOMPARE(read("focus.txt"),QByteArray("dirty fixture\n"));
    }

    void leavingBeforePreviewCompletesDropsQueuedInventory() {
        const auto original = read(".git/index");
        QVERIFY(!original.isEmpty());
        MainWindow window;
        window.show();
        window.activateWindow();
        window.gitPath_ = git_;
        window.pendingOpen_ = root_;
        window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_ && !window.active_, 30000);
        window.workspaceNav_->click();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        window.stagedFiles_->setCurrentCell(0, 0);
        window.stagedPreviewOpen_->setFocus();
        QVERIFY(window.stagedPreviewOpen_->hasFocus());
        QTest::keyClick(window.stagedPreviewOpen_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewBack_->hasFocus());
        const auto direct = window.id_;
        QTest::keyClick(window.previewBack_, Qt::Key_Space);
        QVERIFY(window.stagedPreviewOpen_->hasFocus());
        QCOMPARE(window.id_, direct);

        QVERIFY(tabTo(window.worktreeOpen_, true));
        QTest::keyClick(window.worktreeOpen_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(tabTo(window.worktreeBack_, true));
        const auto listed = window.id_;
        QTest::keyClick(window.worktreeBack_, Qt::Key_Space);
        QVERIFY(window.worktreeOpen_->hasFocus());
        QCOMPARE(window.id_, listed);
        QTest::keyClick(window.worktreeOpen_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        auto *table = window.worktreePane_->findChild<QTableView *>("worktreeTrackedFiles");
        auto *filter = window.worktreePane_->findChild<QLineEdit *>("trackedFileFilter");
        QVERIFY(table && filter && filter->hasFocus());
        QTest::keyClick(filter, Qt::Key_Return);
        QVERIFY(table->hasFocus());
        const auto before = window.id_;
        QTest::keyClick(table, Qt::Key_Return);
        QVERIFY(window.active_ && window.active_->request.has_staged_preview());
        // Go back twice before delivering the preview's reply. The rebind is
        // waiting for cancellation, and must never be dispatched off-page.
        QVERIFY(window.previewBack_->hasFocus());
        QTest::keyClick(window.previewBack_, Qt::Key_Space);
        QVERIFY(window.worktreeBack_->hasFocus() && window.cancelSent_);
        QVERIFY(window.pending_ && window.pending_->request.has_tracked());
        QTest::keyClick(window.worktreeBack_, Qt::Key_Space);
        QVERIFY(!window.pending_ && !window.workspaceView_);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.pages_->currentWidget(), window.workspacePage_);
        QVERIFY(window.workspaceNav_->hasFocus() && window.hasRepo_);
        QCOMPARE(window.id_, before + 2); // Preview and one cancellation.
        QCOMPARE(table->model()->rowCount(), 0);
        QCOMPARE(window.previewModel_.loaded(), 0);
        QCOMPARE(read(".git/index"), original);
        QCOMPARE(read("focus.txt"), QByteArray("worktree\n"));
        QVERIFY(!QFile::exists(QDir(root_).filePath(".git/index.lock")));
    }

    void keyboardInventoryDraftLockAndReturn() {
        QVERIFY(write("other.txt", "other index\n"));
        QVERIFY(git({"add", "--", "other.txt"}));
        QVERIFY(write("other.txt", "other worktree\n"));
        const auto original = read(".git/index");
        QVERIFY(!original.isEmpty());
        const auto lock = QStringLiteral(".git/index.lock");
        MainWindow window;
        window.show();
        window.activateWindow();
        window.gitPath_ = git_;
        window.pendingOpen_ = root_;
        window.core_.start();
        QTRY_VERIFY_WITH_TIMEOUT(window.hasRepo_ && !window.active_, 30000);
        window.workspaceNav_->setFocus();
        QTRY_VERIFY(window.workspaceNav_->hasFocus());
        QTest::keyClick(window.workspaceNav_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.stagedFiles_->rowCount(), 2);
        QVERIFY(tabTo(window.stagedRefresh_));
        QTest::keyClick(window.stagedRefresh_, Qt::Key_Tab);
        QVERIFY(window.worktreeOpen_->hasFocus());
        QTest::keyClick(window.worktreeOpen_, Qt::Key_Tab);
        QVERIFY(window.stagedFilter_->hasFocus());
        QTest::keyClick(window.stagedFilter_, Qt::Key_Tab);
        QVERIFY(window.stagedFiles_->hasFocus());
        QTest::keyClick(window.stagedFiles_, Qt::Key_Tab);
        QVERIFY(!window.stagedFiles_->hasFocus());
        QVERIFY(tabTo(window.worktreeOpen_, true));
        QTest::keyClick(window.worktreeOpen_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        auto *filter = window.worktreePane_->findChild<QLineEdit *>("trackedFileFilter");
        auto *group = window.worktreePane_->findChild<QComboBox *>("worktreeStatusFilter");
        auto *table = window.worktreePane_->findChild<QTableView *>("worktreeTrackedFiles");
        auto *inspect = window.worktreePane_->findChild<QPushButton *>("worktreeOpenStaged");
        QVERIFY(filter && group && table && inspect);
        QVERIFY(filter->hasFocus());
        const auto inventoryId = window.id_;
        const auto snapshot = window.stagedList_.snapshot_id();
        QInputMethodEvent preedit(QStringLiteral("候选"), {});
        QApplication::sendEvent(filter, &preedit);
        QTest::keyClick(filter, Qt::Key_Return);
        QVERIFY(filter->hasFocus());
        QInputMethodEvent commit;
        commit.setCommitString(QStringLiteral("无匹配"));
        QApplication::sendEvent(filter, &commit);
        QCOMPARE(table->model()->rowCount(), 0);
        QTest::keyClick(filter, Qt::Key_Return);
        QVERIFY(filter->hasFocus() && !inspect->isEnabled());
        QTest::keyClick(filter, Qt::Key_Escape);
        QTest::keyClicks(filter, "FOC");
        QTest::keyClick(filter, Qt::Key_Tab);
        QVERIFY(group->hasFocus());
        QTest::keyClick(group, Qt::Key_Down);
        QCOMPARE(group->currentData().toInt(), int(TrackedFilesModel::Filter::Staged));
        QCOMPARE(table->model()->rowCount(), 1);
        QTest::keyClick(group, Qt::Key_Tab);
        QVERIFY(table->hasFocus());
        QTest::keyClick(table, Qt::Key_Space);
        QVERIFY(inspect->isEnabled());
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), QByteArray("focus.txt"));
        QVERIFY(!window.active_ && !window.pending_);
        QCOMPARE(window.id_, inventoryId);
        QTest::keyClick(table, Qt::Key_Return);
        QVERIFY(window.active_ && window.active_->request.has_staged_preview());
        QCOMPARE(window.id_, inventoryId + 1);
        QCOMPARE(window.previewPath_, QByteArray("focus.txt"));
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewBack_->hasFocus());
        QVERIFY(tabTo(window.draftMode_));
        QTest::keyClick(window.draftMode_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.previewModel_.loaded(), 2);
        QVERIFY(tabTo(window.previewView_));
        QTest::keyClick(window.previewView_, Qt::Key_Home);
        QTest::keyClick(window.previewView_, Qt::Key_Right);
        QTest::keyClick(window.previewView_, Qt::Key_Space);
        QCOMPARE(window.previewModel_.selection().removed, 1);
        QVERIFY(tabTo(window.draftHunk_));
        QTest::keyClick(window.draftHunk_, Qt::Key_Space);
        QCOMPARE(window.previewModel_.selection().restored, 1);
        QVERIFY(write(lock, "external owner", true));
        QVERIFY(tabTo(window.draftVerify_));
        QTest::keyClick(window.draftVerify_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewModel_.draftSuspended());
        QVERIFY(!window.draftVerify_->isEnabled() && !window.draftClear_->isEnabled());
        QCOMPARE(read(lock), QByteArray("external owner"));
        const auto busyId = window.id_;
        QVERIFY(QFile::remove(QDir(root_).filePath(lock)));
        QVERIFY(tabTo(window.previewRetry_));
        QCOMPARE(window.id_, busyId);
        QTest::keyClick(window.previewRetry_, Qt::Key_Space);
        QVERIFY(window.active_ && window.active_->request.has_unstage_recheck());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.id_, busyId + 1);
        QVERIFY(!window.previewModel_.draftSuspended() && window.draftVerify_->isEnabled());
        QVERIFY(window.draftResult_->text().isEmpty());
        QCOMPARE(window.previewModel_.selection().removed, 1);
        QCOMPARE(window.previewModel_.selection().restored, 1);

        QVERIFY(tabTo(window.previewBack_));
        QTest::keyClick(window.previewBack_, Qt::Key_Space);
        QVERIFY(window.active_ && window.active_->request.has_tracked());
        QVERIFY(!window.active_->request.tracked().include_untracked());
        QVERIFY(!window.active_->request.tracked().use_repository_ignores());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.id_, busyId + 2);
        QVERIFY(table->hasFocus() && inspect->isEnabled());
        QCOMPARE(filter->text(), QStringLiteral("FOC"));
        QCOMPARE(group->currentData().toInt(), int(TrackedFilesModel::Filter::Staged));
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), QByteArray("focus.txt"));
        QCOMPARE(window.previewModel_.loaded(), 0);
        QCOMPARE(read(".git/index"), original);

        // A locked refresh must preserve the view without polling. Once
        // unlocked a new path occupies the old row, but never the old selection.
        QVERIFY(write(lock, "refresh owner", true));
        QVERIFY(tabTo(window.inventoryRefresh_, true));
        QTest::keyClick(window.inventoryRefresh_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.inventoryRefresh_->hasFocus() && window.workspaceView_);
        QCOMPARE(table->model()->rowCount(), 0);
        QCOMPARE(read(lock), QByteArray("refresh owner"));
        QVERIFY(QFile::remove(QDir(root_).filePath(lock)));
        QVERIFY(write("a-focus.txt", "additional\n"));
        QVERIFY(git({"add", "--", "a-focus.txt"}));
        const auto changed = read(".git/index");
        QVERIFY(changed != original);
        const auto refreshId = window.id_;
        QTest::keyClick(window.inventoryRefresh_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.id_, refreshId + 2);
        QVERIFY(table->hasFocus() && !window.workspaceView_);
        QVERIFY(window.stagedList_.snapshot_id() != snapshot);
        QCOMPARE(table->model()->rowCount(), 2);
        QCOMPARE(table->currentIndex().row(), 1);
        QCOMPARE(table->selectionModel()->selectedRows().size(), 1);
        QCOMPARE(table->currentIndex().data(Qt::UserRole).toByteArray(), QByteArray("focus.txt"));
        QTest::keyClick(table, Qt::Key_Return);
        QVERIFY(window.active_ && window.active_->request.has_staged_preview());
        const auto &query = window.active_->request.staged_preview();
        QVERIFY(query.path_key() == "focus.txt" && query.staged_snapshot_id() == window.stagedList_.snapshot_id());
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(read(".git/index"), changed);

        // An external change during the preview invalidates its return path.
        QVERIFY(git({"add", "--", "other.txt"}));
        const auto latest = read(".git/index");
        QVERIFY(latest != changed);
        QVERIFY(tabTo(window.previewRetry_));
        QTest::keyClick(window.previewRetry_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.previewSnapshot_.empty() && window.stagedList_.snapshot_id().empty());
        QVERIFY(!window.workspaceView_ && !window.previewRetry_->isEnabled());
        QCOMPARE(window.previewBack_->text(), QStringLiteral("返回工作区"));
        const auto staleId = window.id_;
        QVERIFY(tabTo(window.previewBack_));
        QTest::keyClick(window.previewBack_, Qt::Key_Space);
        QVERIFY(window.stagedRefresh_->hasFocus() && !window.worktreeOpen_->isEnabled());
        QCOMPARE(window.pages_->currentWidget(), window.workspacePage_);
        QCOMPARE(window.id_, staleId);
        QVERIFY(!window.active_ && !window.pending_);
        QCOMPARE(read(".git/index"), latest);
        QCOMPARE(read("focus.txt"), QByteArray("worktree\n"));
        QCOMPARE(read("other.txt"), QByteArray("other worktree\n"));
        QCOMPARE(read("a-focus.txt"), QByteArray("additional\n"));
        QVERIFY(!QFile::exists(QDir(root_).filePath(lock)));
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
        // A later reply must not steal focus from a different control.
        window.workspaceNav_->setFocus();
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QVERIFY(window.workspaceNav_->hasFocus());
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
        QVERIFY(window.worktreeBack_->hasFocus());
        QTest::keyClick(window.worktreeBack_, Qt::Key_Space);
        QTRY_VERIFY_WITH_TIMEOUT(!window.active_, 30000);
        QCOMPARE(window.pages_->currentWidget(), window.workspacePage_);
        QVERIFY(window.workspaceNav_->hasFocus() && !window.pending_);
        QCOMPARE(window.id_, leaving + 2); // refresh and cancellation only
        QCOMPARE(table->model()->rowCount(), 0);
        QVERIFY(!window.workspaceView_ && window.stagedList_.snapshot_id().empty());
        QCOMPARE(read(".git/index"), refreshed);
    }
};

int main(int argc,char **argv) {
    // Keep ordinary QTEST_MAIN behavior while providing a reliable explicit
    // file sink for Qt metaobject test discovery even on Windows GUI runners.
    TESTLIB_SELFCOVERAGE_START("WorkspaceFlowTest")
    QTest::Internal::callInitMain<WorkspaceFlowTest>();
    QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs); // actual deterministic Qt file-dialog widgets, not native OS modal handles
    QTEST_MAIN_SETUP()
    WorkspaceFlowTest test;
    if(app.arguments().size()==3&&app.arguments().at(1)=="--gitdock-list-tests"){
        const auto &meta=WorkspaceFlowTest::staticMetaObject;
        QStringList names;
        for(int i=meta.methodOffset();i<meta.methodCount();++i){
            auto method=meta.method(i);const auto name=QString::fromLatin1(method.name());
            if(method.methodType()!=QMetaMethod::Slot||method.access()!=QMetaMethod::Private||method.parameterCount()!=0||
               method.returnType()!=QMetaType::Void||name.endsWith("_data")||
               name=="init"||name=="cleanup"||name=="initTestCase"||name=="cleanupTestCase")continue;
            names<<name;
        }
        if(names.isEmpty()||names.size()!=QSet<QString>(names.begin(),names.end()).size())return 2;
        QFile result(app.arguments().at(2));const auto data=names.join('\n').toUtf8()+"\n";
        return result.open(QIODevice::WriteOnly|QIODevice::NewOnly)&&result.write(data)==data.size()?0:2;
    }
    QTEST_SET_MAIN_SOURCE_PATH
    return QTest::qExec(&test,argc,argv);
}
#include "WorkspaceFlowTest.moc"
