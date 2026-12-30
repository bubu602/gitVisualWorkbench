#pragma once

#include <QAbstractTableModel>
#include <QString>
#include <QVector>
#include <optional>

// Internal display model. Its inputs carry presentation rows only.
class WorktreePreviewModel final : public QAbstractTableModel {
public:
    enum class Kind { Text, Masked, NonUtf8 };
    enum class Ending { Lf, CrLf, NoFinalNewline };
    enum class Disposition { Text, EqualBytes, Missing, Mode, Binary, LineLimit };
    struct Anchor { quint32 sourceLine; bool added; };
    struct Edit {quint32 hunk; bool added; quint32 ordinal; bool operator==(const Edit &o) const{return hunk==o.hunk&&added==o.added&&ordinal==o.ordinal;}};
    struct Line {
        Anchor anchor;
        Kind kind;
        Ending ending;
        QString text;
        bool truncated = false;
        bool escapedControls = false;
        std::optional<Edit> edit;
    };
    struct Page {
        quint64 generation;
        int offset;
        int nextOffset;
        int total;
        QVector<Line> lines;
        Disposition disposition = Disposition::Text;
    };

    using QAbstractTableModel::QAbstractTableModel;
    int rowCount(const QModelIndex &parent = {}) const override;
    int columnCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QVariant headerData(int section, Qt::Orientation orientation, int role) const override;
    std::optional<Anchor> anchor(const QModelIndex &index) const;
    std::optional<Edit> edit(const QModelIndex &) const;
    bool complete() const{return total_>0&&lines_.size()==total_;}
    bool select(quint64 generation);
    bool append(Page page);
    void retire(quint64 generation);

private:
    void reset(bool accepting);
    std::optional<quint64> generation_;
    bool accepting_ = false;
    int total_ = -1;
    qsizetype textBytes_ = 0;
    QVector<Line> lines_;
};
