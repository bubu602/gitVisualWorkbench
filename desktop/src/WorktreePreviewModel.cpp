#include "WorktreePreviewModel.h"

#include <QCoreApplication>
#include <utility>

namespace {
constexpr int MaxRows = 20000;
constexpr int MaxPage = 200;
constexpr qsizetype MaxTextBytes = 2 * 1024 * 1024;

QString label(const char *text) {
    return QCoreApplication::translate("WorktreePreviewModel", text);
}
}

int WorktreePreviewModel::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : static_cast<int>(lines_.size());
}

int WorktreePreviewModel::columnCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : 3;
}

std::optional<WorktreePreviewModel::Anchor> WorktreePreviewModel::anchor(const QModelIndex &index) const {
    if (!index.isValid() || index.model() != this || index.row() >= lines_.size())
        return std::nullopt;
    return lines_[index.row()].anchor;
}

QVariant WorktreePreviewModel::data(const QModelIndex &index, int role) const {
    if (!anchor(index))
        return {};
    const auto &line = lines_[index.row()];
    if (role == Qt::ToolTipRole && index.column() == 2) {
        switch (line.ending) {
        case Ending::Lf: return QStringLiteral("LF");
        case Ending::CrLf: return QStringLiteral("CRLF");
        case Ending::NoFinalNewline: return label("无末尾换行");
        }
    }
    if (role != Qt::DisplayRole)
        return {};
    switch (index.column()) {
    case 0: return line.anchor.added ? QStringLiteral("+") : QStringLiteral("−");
    case 1: return line.anchor.sourceLine;
    case 2:
        switch (line.kind) {
        case Kind::Text: return line.text;
        case Kind::Masked: return label("[敏感内容已隐藏]");
        case Kind::NonUtf8: return label("[非 UTF-8 内容，不显示原始字节]");
        }
    }
    return {};
}

void WorktreePreviewModel::reset(bool accepting) {
    beginResetModel();
    accepting_ = accepting;
    total_ = -1;
    textBytes_ = 0;
    lines_.clear();
    endResetModel();
}

bool WorktreePreviewModel::select(quint64 generation) {
    if (generation_ && generation <= *generation_)
        return false;
    generation_ = generation;
    reset(true);
    return true;
}

void WorktreePreviewModel::retire(quint64 generation) {
    if (generation_ == generation)
        reset(false);
}

bool WorktreePreviewModel::append(Page page) {
    if (!accepting_ || generation_ != page.generation || page.offset != lines_.size())
        return false;
    if (page.total < 0 || page.total > MaxRows || (total_ >= 0 && total_ != page.total) ||
        page.lines.size() > MaxPage || page.nextOffset != page.offset + page.lines.size() ||
        page.nextOffset > page.total || (page.lines.isEmpty() && page.nextOffset != page.total)) {
        retire(page.generation);
        return false;
    }
    auto bytes = textBytes_;
    for (const auto &line : page.lines) {
        if (line.anchor.sourceLine == 0 || (line.kind != Kind::Text && !line.text.isEmpty()) ||
            line.text.size() > MaxTextBytes - bytes) {
            retire(page.generation);
            return false;
        }
        bytes += line.text.toUtf8().size();
        if (bytes > MaxTextBytes) {
            retire(page.generation);
            return false;
        }
    }
    total_ = page.total;
    textBytes_ = bytes;
    accepting_ = page.nextOffset < page.total;
    if (!page.lines.isEmpty()) {
        beginInsertRows({}, page.offset, page.nextOffset - 1);
        for (auto &line : page.lines)
            lines_.append(std::move(line));
        endInsertRows();
    }
    return true;
}
