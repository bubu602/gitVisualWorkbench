#pragma once
#include <QAbstractTableModel>
#include <QVector>
#include <optional>
#include <set>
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
    Qt::ItemFlags flags(const QModelIndex &index) const override;
    bool setData(const QModelIndex &index,const QVariant &value,int role) override;
    QVariant headerData(int section,Qt::Orientation orientation,int role) const override;
    void clear(bool unstage=false);
    void clearChecks();
    struct HunkSelection { int first, end, checked; bool complete; };
    std::optional<HunkSelection> hunkSelection(const QModelIndex &index) const;
    bool toggleHunk(const QModelIndex &index);
    struct Selection { int removed=0, restored=0, hidden=0, limited=0; };
    Selection selection() const;
    bool fillDraft(gitdock::v1::UnstageDraftQuery &query) const;
    bool draftSuspended() const { return suspended_; }
    bool suspendDraft();
    bool resumeDraft(const gitdock::v1::UnstageRechecked &result);
    bool append(const gitdock::v1::FilePreview &page);
    void setLayout(bool split,bool hideWhitespace,bool review=false);
    bool split() const {return split_;}
    int loaded() const {return edits_.size();}
    std::optional<Anchor> anchor(const QModelIndex &index) const;
    QModelIndex locate(const Anchor &anchor) const;
signals:
    void checksChanged();
private:
    struct Row {int before=-1,after=-1;};
    void rebuild();
    int at(const QModelIndex &index) const;
    bool codeColumn(int column) const;
    QVector<gitdock::v1::FilePreviewLine> edits_;
    QVector<Row> rows_;
    // Positions in the append-only, validated edit stream, never view rows.
    std::set<int> checked_;
    std::string snapshot_, tree_, path_;
    quint32 total_=0;
    bool split_=true,hide_=false,unstage_=false,review_=false,suspended_=false;
};
