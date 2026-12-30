#include "TrackedFilesModel.h"

int TrackedFilesModel::rowCount(const QModelIndex &p) const { return p.isValid() ? 0 : rows_.size(); }
int TrackedFilesModel::columnCount(const QModelIndex &p) const { return p.isValid() ? 0 : 5; }

const TrackedFilesModel::File *TrackedFilesModel::file(int row) const {
    return row >= 0 && row < rows_.size() ? &files_[rows_[row]] : nullptr;
}

void TrackedFilesModel::replace(QVector<File> files) {
    beginResetModel();
    rows_.clear();
    files_ = std::move(files);
    observations_.clear();rawObservations_=false;
    pending_.clear();
    endResetModel();
}

void TrackedFilesModel::statusChanged() {
    if (!rows_.isEmpty()) emit dataChanged(index(0, 2), index(rowCount() - 1, 2));
}

void TrackedFilesModel::pending(const QVector<QByteArray> &keys) {
    pending_ = QSet<QByteArray>(keys.begin(), keys.end());
    statusChanged();
}

void TrackedFilesModel::observe(QHash<QByteArray, Disposition> results) {
    observations_ = std::move(results);rawObservations_=false;
    pending_.clear();
    statusChanged();
}

void TrackedFilesModel::observeRaw(QHash<QByteArray, Disposition> results) {
    observations_=std::move(results);rawObservations_=!observations_.isEmpty();pending_.clear();statusChanged();
}

TrackedFilesModel::Filter TrackedFilesModel::state(const File &file) const {
    if (!file.ordinary()) return Filter::All;
    const auto observation = observations_.constFind(file.pathKey);
    if (observation == observations_.cend()) return Filter::Unchecked;
    switch (*observation) {
    case Disposition::EqualBytes: return Filter::Equal;
    case Disposition::Mode:
    case Disposition::Missing: return Filter::Review;
    case Disposition::Binary:
    case Disposition::LineLimit:
    case Disposition::Text: return Filter::Changed;
    }
    return Filter::Review;
}

bool TrackedFilesModel::matches(const File &file, Filter filter) const {
    switch (filter) {
    case Filter::All: return true;
    case Filter::Staged: return file.stagedChange;
    case Filter::Renames: return file.renamed;
    case Filter::Conflicts: return file.conflict;
    case Filter::Special: return file.entry == Entry::Special || file.entry == Entry::Summary;
    case Filter::Both: return file.stagedChange && state(file) == Filter::Changed;
    default: return state(file) == filter;
    }
}

TrackedFilesModel::Totals TrackedFilesModel::totals() const {
    Totals totals;
    for (const auto &file : files_) {
        totals.staged += file.stagedChange;
        totals.conflicts += file.conflict;
        totals.untracked += file.untracked;
        totals.special += matches(file, Filter::Special);
        switch (state(file)) {
        case Filter::Changed:
            ++totals.changed;
            totals.both += file.stagedChange;
            break;
        case Filter::Review: ++totals.review; break;
        case Filter::Equal: ++totals.equal; break;
        case Filter::Unchecked: ++totals.unchecked; break;
        default: break;
        }
    }
    return totals;
}

void TrackedFilesModel::filter(const QString &needle, Filter filter, bool untrackedOnly) {
    beginResetModel();
    rows_.clear();
    for (int n = 0; n < files_.size(); ++n) {
        const auto &file = files_[n];
        if (untrackedOnly && !file.untracked) continue;
        if (matches(file, filter) && file.displayPath.contains(needle, Qt::CaseInsensitive))
            rows_.append(n);
    }
    endResetModel();
}

QString TrackedFilesModel::label(Disposition status) {
    switch (status) {
    case Disposition::Text: return tr("内容修改");
    case Disposition::EqualBytes: return tr("字节一致");
    case Disposition::Missing: return tr("路径无法确认");
    case Disposition::Mode: return tr("模式无法确认");
    case Disposition::Binary: return tr("二进制修改");
    case Disposition::LineLimit: return tr("修改 · 超出行预算");
    }
    return tr("未检查");
}

QVariant TrackedFilesModel::data(const QModelIndex &i, int role) const {
    if (!i.isValid() || i.model() != this) return {};
    const auto *item = file(i.row());
    if (!item) return {};
    if (role == Qt::UserRole) return item->pathKey;
    if (role == Qt::UserRole + 1) return item->untracked;
    if (role == Qt::AccessibleDescriptionRole)
        return tr("%1，第 %2 行，共 %3 行").arg(headerData(i.column(), Qt::Horizontal, Qt::DisplayRole).toString())
            .arg(i.row() + 1).arg(rowCount());
    if (role != Qt::DisplayRole && role != Qt::ToolTipRole && role != Qt::AccessibleTextRole) return {};
    QString text;
    switch (i.column()) {
    case 0: text = item->displayPath; break;
    case 1: text = item->staged; break;
    case 2:
        if (item->untracked) text = tr("未跟踪");
        else if (!item->ordinary()) text = item->category;
        else if (pending_.contains(item->pathKey)) text = tr("正在核对…");
        else if (observations_.contains(item->pathKey)) text = rawObservations_ ?
            tr("原始：%1").arg(label(observations_.value(item->pathKey))) : label(observations_.value(item->pathKey));
        else text = tr("未检查");
        break;
    case 3: text = item->mode; break;
    case 4: text = item->oid; break;
    default: return {};
    }
    return role == Qt::ToolTipRole ? QStringLiteral("<qt>%1</qt>").arg(text.toHtmlEscaped()) : text;
}

QVariant TrackedFilesModel::headerData(int section, Qt::Orientation orientation, int role) const {
    if (orientation != Qt::Horizontal || role != Qt::DisplayRole) return {};
    switch (section) {
    case 0: return tr("文件路径");
    case 1: return tr("HEAD → 索引");
    case 2: return tr("索引 → 工作树");
    case 3: return tr("索引模式");
    case 4: return tr("索引对象");
    default: return {};
    }
}
