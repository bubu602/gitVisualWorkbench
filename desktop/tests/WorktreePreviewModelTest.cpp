#include "WorktreePreviewModel.h"

#include <QCoreApplication>

#define CHECK(condition) do { if (!(condition)) qFatal("Check failed at line %d: %s", __LINE__, #condition); } while (false)

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    using Model = WorktreePreviewModel;
    Model model;
    const auto args = app.arguments();
    if (args.size() > 1) {
        CHECK(args.size() == 4 && args[1] == QStringLiteral("--fixture-pages"));
        CHECK(model.select(2));
        for (int expected = 0; expected < 2; ++expected) {
            const auto fields = args[expected + 2].split(u'\t');
            CHECK(fields.size() == 7);
            CHECK(fields[0] == QString::number(expected) && fields[1] == QString::number(expected + 1));
            CHECK(fields[2] == QStringLiteral("2") && fields[3] == QStringLiteral("1"));
            CHECK(fields[4] == QString::number(expected));
            CHECK(fields[5] == (expected == 0 ? QStringLiteral("CrLf") : QStringLiteral("NoFinalNewline")));
            const auto ending = expected == 0 ? Model::Ending::CrLf : Model::Ending::NoFinalNewline;
            CHECK(model.append({2, fields[0].toInt(), fields[1].toInt(), fields[2].toInt(),
                {{{fields[3].toUInt(), fields[4] == QStringLiteral("1")}, Model::Kind::Text, ending, fields[6]}}}));
        }
        CHECK(model.rowCount() == 2);
        CHECK(model.data(model.index(0, 2), Qt::DisplayRole) == QStringLiteral("index line"));
        CHECK(model.data(model.index(1, 2), Qt::DisplayRole) == QStringLiteral("worktree line"));
        CHECK(model.data(model.index(0, 2), Qt::ToolTipRole) == QStringLiteral("CRLF"));
        CHECK(model.anchor(model.index(1, 2))->added);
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
}
