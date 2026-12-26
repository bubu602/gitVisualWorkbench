#pragma once
#include <QAbstractTableModel>
#include <QVector>
#include <optional>
#include "gitdock.pb.h"

// Bounded virtual table: line identity belongs to the snapshot, not the
// visible row, layout, page, or filtered string. No operation writes Git.
class FilePreviewModel final : public QAbstractTableModel {
    Q_OBJECT
public:
    struct Anchor { quint32 hunk, ordinal; bool added; };
    explicit FilePreviewModel(QObject *parent=nullptr):QAbstractTableModel(parent) {}
    static constexpr int Limit=20000;
    int rowCount(const QModelIndex &parent={}) const override;
    int columnCount(const QModelIndex &parent={}) const override;
    QVariant data(const QModelIndex &index,int role) const override;
    QVariant headerData(int section,Qt::Orientation orientation,int role) const override;
    void clear();
    bool append(const gitdock::v1::FilePreview &page);
    void setLayout(bool split,bool hideWhitespace);
    bool split() const {return split_;}
    int loaded() const {return edits_.size();}
    std::optional<Anchor> anchor(const QModelIndex &index) const;
    QModelIndex locate(const Anchor &anchor) const;
private:
    struct Row {int before=-1,after=-1;};
    void rebuild();
    int at(const QModelIndex &index) const;
    QVector<gitdock::v1::FilePreviewLine> edits_;
    QVector<Row> rows_;
    std::string snapshot_;
    quint32 total_=0;
    bool split_=true,hide_=false;
};
