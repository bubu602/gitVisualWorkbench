#pragma once
#include <QAbstractTableModel>
#include <QStyledItemDelegate>
#include <QVector>
#include <QStringList>
#include <QSet>
#include <QHash>
#include "gitdock.pb.h"

struct GraphRow {
    int node = 0;
    QVector<QPair<int,int>> edges; // lane above -> lane below; -1 stands for the node
    bool degraded = false;
};

class HistoryModel final : public QAbstractTableModel {
    Q_OBJECT
public:
    explicit HistoryModel(QObject *parent = nullptr);
    static constexpr int Limit = 5000;
    static constexpr int LaneLimit = 32;
    enum { GraphRole = Qt::UserRole + 1, BranchLabelsRole };
    int rowCount(const QModelIndex &parent = {}) const override;
    int columnCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QVariant headerData(int section, Qt::Orientation orientation, int role) const override;
    void clear();
    void setBranchLabels(const QHash<QString,QStringList> &labels);
    bool append(const gitdock::v1::HistoryBatch &batch);
    const gitdock::v1::Revision *revision(int row) const;
    const GraphRow *graph(int row) const;
    int widestLane() const { return widest_; }
    int nextMatch(const QString &needle, int after) const;
    bool degraded() const { return degraded_; }
private:
    GraphRow layout(const gitdock::v1::Revision &r);
    QVector<gitdock::v1::Revision> rows_;
    QVector<GraphRow> graph_;
    QStringList lanes_;
    QSet<QString> seen_;
    QHash<QString,QStringList> branchLabels_;
    int widest_ = 1;
    bool degraded_ = false;
};
class GraphDelegate final : public QStyledItemDelegate {
    Q_OBJECT
public:
    using QStyledItemDelegate::QStyledItemDelegate;
    void paint(QPainter *painter, const QStyleOptionViewItem &option, const QModelIndex &index) const override;
};

class HistorySubjectDelegate final : public QStyledItemDelegate {
    Q_OBJECT
public:
    using QStyledItemDelegate::QStyledItemDelegate;
    void paint(QPainter *,const QStyleOptionViewItem &,const QModelIndex &) const override;
};
