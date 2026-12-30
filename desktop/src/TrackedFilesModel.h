#pragma once

#include "WorktreePreviewModel.h"
#include <QHash>
#include <QSet>

// A single inventory, keyed by original path bytes. Labels may collide or
// be truncated. Neither a label nor a displayed object ID authorizes a read.
class TrackedFilesModel final : public QAbstractTableModel {
public:
    using Disposition = WorktreePreviewModel::Disposition;
    enum class Entry { Regular, Special, Deleted, Summary };
    enum class Filter { All, Staged, Renames, Conflicts, Special, Unchecked, Changed, Both, Review, Equal };
    struct File {
        QByteArray pathKey;
        QString displayPath, staged, mode, oid;
        bool untracked = false;
        Entry entry = Entry::Regular;
        bool stagedChange = false, conflict = false, renamed = false;
        QString category, headMode, headOid, note;
        bool ordinary() const { return !untracked && entry == Entry::Regular; }
    };
    struct Totals {
        int staged = 0, conflicts = 0, untracked = 0, special = 0, unchecked = 0;
        int changed = 0, both = 0, review = 0, equal = 0;
    };

    using QAbstractTableModel::QAbstractTableModel;
    int rowCount(const QModelIndex &p = {}) const override;
    int columnCount(const QModelIndex &p = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QVariant headerData(int section, Qt::Orientation orientation, int role) const override;
    int total() const { return files_.size(); }
    Totals totals() const;
    const File *file(int row) const;
    void replace(QVector<File> files);
    void filter(const QString &needle, Filter filter, bool untrackedOnly);
    void pending(const QVector<QByteArray> &keys);
    void observe(QHash<QByteArray, Disposition> results);
    void observeRaw(QHash<QByteArray, Disposition> results);
    bool rawObservations() const {return rawObservations_;}
    bool hasResults() const { return !observations_.isEmpty(); }
    static QString label(Disposition status);
private:
    Filter state(const File &file) const;
    bool matches(const File &file, Filter filter) const;
    void statusChanged();
    QVector<File> files_;
    QVector<int> rows_;
    QHash<QByteArray, Disposition> observations_;
    bool rawObservations_=false;
    QSet<QByteArray> pending_;
};
