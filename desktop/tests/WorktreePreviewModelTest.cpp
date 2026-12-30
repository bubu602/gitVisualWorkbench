#include "WorktreePreviewModel.h"
#include "WorktreePreviewPane.h"

#include <QApplication>
#include <QPushButton>
#include <QTableView>

#define CHECK(condition) do { if (!(condition)) qFatal("Check failed at line %d: %s", __LINE__, #condition); } while (false)

int main(int argc, char **argv) {
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    using Model = WorktreePreviewModel;
    Model model;
    const auto args = app.arguments();
    if (args.size() > 1) {
        CHECK(args.size() == 4 && args[1] == QStringLiteral("--fixture-pages"));
        WorktreePreviewPane pane;
        auto *next = pane.findChild<QPushButton *>("worktreePreviewNext");
        auto *cancel = pane.findChild<QPushButton *>("worktreePreviewCancel");
        auto *view = pane.findChild<QTableView *>("worktreeDiff");
        CHECK(next && cancel && view);
        auto *display = static_cast<WorktreePreviewModel *>(view->model());
        quint64 generation = 0;
        quint64 canceled = 0;
        int requested = -1;
        const auto metadata = args[2].split(u'\t');
        CHECK(metadata.size() == 10);
        const WorktreePreviewPane::Selection selected{QByteArray::fromHex(metadata[7].toLatin1()),
            metadata[8].toLatin1(), QByteArray::fromHex(metadata[9].toLatin1())};
        CHECK(selected.pathKey == "tracked.txt");
        auto *files = pane.findChild<QTableView *>("worktreeTrackedFiles");
        auto *open = pane.findChild<QPushButton *>("worktreeOpenTracked");
        CHECK(files && open);
        const auto request = [&](const WorktreePreviewPane::Selection &bound, quint64 g, int offset) {
            CHECK(bound.treeId == selected.treeId && bound.stagedSnapshotId == selected.stagedSnapshotId);
            CHECK(bound.pathKey == selected.pathKey);
            generation = g;
            requested = offset;
        };
        const auto stop = [&](quint64 g) { canceled = g; };
        const auto offer = [&] {
            return pane.offerTrackedFiles(selected.treeId, selected.stagedSnapshotId,
                {{selected.pathKey, QStringLiteral("tracked.txt")}}, request, stop);
        };
        CHECK(offer());
        CHECK(files->model()->rowCount() == 1 && !open->isEnabled() && requested == -1);
        files->setCurrentIndex(files->model()->index(0, 0));
        CHECK(open->isEnabled() && requested == -1);
        open->click();
        CHECK(!open->isEnabled() && requested == 0);
        const quint64 oldGeneration = generation;
        cancel->click();
        CHECK(canceled == oldGeneration);
        CHECK(open->isEnabled());
        open->click();
        CHECK(generation > oldGeneration && requested == 0);
        for (int expected = 0; expected < 2; ++expected) {
            const auto fields = args[expected + 2].split(u'\t');
            CHECK(fields.size() == 10);
            CHECK(fields.mid(7) == metadata.mid(7));
            CHECK(fields[0] == QString::number(expected) && fields[1] == QString::number(expected + 1));
            CHECK(fields[2] == QStringLiteral("2") && fields[3] == QStringLiteral("1"));
            CHECK(fields[4] == QString::number(expected));
            CHECK(fields[5] == (expected == 0 ? QStringLiteral("CrLf") : QStringLiteral("NoFinalNewline")));
            const auto ending = expected == 0 ? Model::Ending::CrLf : Model::Ending::NoFinalNewline;
            Model::Page page{oldGeneration, fields[0].toInt(), fields[1].toInt(), fields[2].toInt(),
                {{{fields[3].toUInt(), fields[4] == QStringLiteral("1")}, Model::Kind::Text, ending, fields[6]}}};
            pane.receive(page);
            CHECK(display->rowCount() == expected);
            CHECK(requested == expected);
            page.generation = generation;
            pane.receive(page);
            CHECK(display->rowCount() == expected + 1);
            if (expected == 0) {
                CHECK(next->isEnabled());
                next->click();
                CHECK(!next->isEnabled());
            }

        }
        CHECK(display->rowCount() == 2);
        CHECK(display->data(display->index(0, 2), Qt::DisplayRole) == QStringLiteral("index line"));
        CHECK(display->data(display->index(1, 2), Qt::DisplayRole) == QStringLiteral("worktree line"));
        CHECK(display->data(display->index(0, 2), Qt::ToolTipRole) == QStringLiteral("CRLF"));
        CHECK(display->anchor(display->index(1, 2))->added);
        CHECK(!next->isEnabled() && !cancel->isEnabled() && open->isEnabled());
        open->click();
        pane.fail(generation, 0, WorktreePreviewPane::Error::Stale);
        CHECK(files->model()->rowCount() == 0 && !open->isEnabled() && display->rowCount() == 0);
        return 0;
    }
    const Model::Line before{{9, false}, Model::Kind::Text, Model::Ending::CrLf, QStringLiteral("old")};
    const Model::Line masked{{11, true}, Model::Kind::Masked, Model::Ending::NoFinalNewline, {}};

    CHECK(model.select(1));
    CHECK(model.append({1, 0, 1, 2, {before}}));
    CHECK(model.anchor(model.index(0, 1))->sourceLine == 9);
    CHECK(model.data(model.index(0, 2), Qt::ToolTipRole) == QStringLiteral("CRLF"));
    CHECK(model.select(2));
    CHECK(!model.append({1, 1, 2, 2, {masked}}));
    CHECK(model.rowCount() == 0);
    CHECK(model.append({2, 0, 1, 2, {before}}));
    CHECK(!model.append({2, 0, 1, 2, {before}}));
    model.retire(1);
    CHECK(model.append({2, 1, 2, 2, {masked}}));
    CHECK(model.rowCount() == 2);
    CHECK(model.anchor(model.index(1, 2))->added);
    CHECK(model.data(model.index(1, 2), Qt::DisplayRole) == QStringLiteral("[敏感内容已隐藏]"));
    CHECK(!model.append({2, 2, 2, 2, {}}));

    CHECK(model.select(3));
    CHECK(model.append({3, 0, 1, 2, {before}}));
    auto invalid = masked;
    invalid.text = QStringLiteral("must never be rendered");
    CHECK(!model.append({3, 1, 2, 2, {invalid}}));
    CHECK(model.rowCount() == 0);
    CHECK(!model.append({3, 0, 1, 1, {before}}));

    CHECK(model.select(4));
    CHECK(model.append({4, 0, 0, 0, {}}));
    CHECK(!model.select(4));
    CHECK(model.select(5));
    model.retire(5);
    CHECK(!model.append({5, 0, 1, 1, {before}}));
    CHECK(model.select(6));
    CHECK(!model.append({6, 0, 1, 20001, {before}}));

    CHECK(model.select(7));
    auto large = before;
    large.text = QString(1024 * 1024, QChar(0x4e00));
    CHECK(!model.append({7, 0, 1, 1, {large}}));
    CHECK(model.rowCount() == 0);

    // Candidate IDs are unavailable until the entire approved display page
    // sequence is loaded; masked text never supplies an ID.
    CHECK(model.select(8));
    auto first=before;first.edit=Model::Edit{0,false,0};
    auto second=masked;second.edit=Model::Edit{0,true,0};
    CHECK(model.append({8,0,1,2,{first}}));
    CHECK(!model.complete()&&!model.edit(model.index(0,0)));
    CHECK(model.append({8,1,2,2,{second}}));
    CHECK(model.complete()&&model.edit(model.index(0,0))==first.edit&&model.edit(model.index(1,0))==second.edit);
    model.retire(8);CHECK(!model.complete()&&!model.edit(model.index(0,0)));
    {
        WorktreePreviewPane pane;
        const WorktreePreviewPane::Selection s{QByteArray("tree"),QByteArray(64,'a'),QByteArray("file")};
        quint64 generation=0;int offset=-1;
        auto request=[&](const WorktreePreviewPane::Selection&,quint64 g,int o){generation=g;offset=o;};
        auto cancel=[](quint64){};
        CHECK(pane.offerTrackedFiles(s.treeId,s.stagedSnapshotId,{{s.pathKey,QStringLiteral("file")}},request,cancel));
        auto *files=pane.findChild<QTableView*>("worktreeTrackedFiles");
        auto *open=pane.findChild<QPushButton*>("worktreeOpenTracked");
        auto *view=pane.findChild<QTableView*>("worktreeDiff");
        auto *block=pane.findChild<QPushButton*>("stageCandidateHunk");
        auto *rows=pane.findChild<QPushButton*>("stageCandidateRows");
        auto *next=pane.findChild<QPushButton*>("worktreePreviewNext");
        CHECK(files&&open&&view&&block&&rows&&next);
        int calls=0;
        pane.setStageRequest([&](const WorktreePreviewPane::Selection&selected,quint64 g,int total,const QVector<Model::Edit>&edits){
            CHECK(selected.pathKey==s.pathKey&&g==generation&&total==2&&edits.size()==2);
            CHECK(edits[0]==*first.edit&&edits[1]==*second.edit);++calls;
        });
        files->setCurrentIndex(files->model()->index(0,0));open->click();CHECK(offset==0);
        pane.receive({generation,0,1,2,{first}});view->selectRow(0);
        CHECK(!block->isEnabled()&&!rows->isEnabled());next->click();CHECK(offset==1);
        pane.receive({generation,1,2,2,{second}});
        view->setCurrentIndex(view->model()->index(0,0));CHECK(block->isEnabled());
        block->click();CHECK(calls==1&&!block->isEnabled()&&!rows->isEnabled());
        pane.finishStageReview(QStringLiteral("candidate only"));CHECK(!block->isEnabled());
    }
}
