#include "HistoryModel.h"
#include <QPainter>
#include <QPainterPath>
#include <QApplication>
#include <QStyle>
#include <QDateTime>
#include <QFontMetrics>
#include <algorithm>
namespace {
QString s(const std::string &value) { return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size())); }
bool validOid(const std::string &value, std::size_t width) {
    return value.size() == width && std::all_of(value.begin(), value.end(), [](char c) {
        return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
    });
}
QColor color(int lane) {
    static const QColor colors[] = {QColor("#164FEB"), QColor("#099A8C"), QColor("#8F4AE8"),
        QColor("#E47D18"), QColor("#C53769"), QColor("#347891")};
    return colors[std::max(lane, 0) % 6];
}
}
HistoryModel::HistoryModel(QObject *parent) : QAbstractTableModel(parent) {}
int HistoryModel::rowCount(const QModelIndex &parent) const { return parent.isValid() ? 0 : rows_.size(); }
int HistoryModel::columnCount(const QModelIndex &parent) const { return parent.isValid() ? 0 : 5; }
const gitdock::v1::Revision *HistoryModel::revision(int row) const { return row >= 0 && row < rows_.size() ? &rows_[row] : nullptr; }
const GraphRow *HistoryModel::graph(int row) const { return row >= 0 && row < graph_.size() ? &graph_[row] : nullptr; }
QVariant HistoryModel::data(const QModelIndex &index, int role) const {
    const auto *r = revision(index.row()); if (!index.isValid() || !r) return {};
    if(role==BranchLabelsRole&&index.column()==1)return branchLabels_.value(s(r->oid()));
    if (role == Qt::ToolTipRole) {
        QString value=index.column()==3?s(r->oid()):index.column()==4?s(r->authored_at()):data(index,Qt::DisplayRole).toString();
        if(index.column()==1&&!branchLabels_.value(s(r->oid())).isEmpty())value+=QStringLiteral("\n")+tr("打开时本地分支：%1").arg(branchLabels_.value(s(r->oid())).join(", "));
        return QStringLiteral("<qt>%1</qt>").arg(value.toHtmlEscaped().replace("\n","<br>"));
    }
    if (role == Qt::ForegroundRole && index.column() == 3) return QColor("#164FEB");
    if (role != Qt::DisplayRole) return {};
    switch (index.column()) {
        case 0: return {};
        case 1: return s(r->subject());
        case 2: return s(r->author());
        case 3: return s(r->oid()).left(8);
        case 4: {
        const auto date=QDateTime::fromString(s(r->authored_at()),Qt::ISODate);
        if(!date.isValid())return s(r->authored_at());
        const auto seconds=date.secsTo(QDateTime::currentDateTimeUtc());
        if(seconds<0)return date.toLocalTime().toString("MM-dd HH:mm");
        if(seconds<60)return tr("刚刚");
        if(seconds<3600)return tr("%1 分钟前").arg(seconds/60);
        if(seconds<86400)return tr("%1 小时前").arg(seconds/3600);
        if(seconds<30*86400)return tr("%1 天前").arg(seconds/86400);
        return date.toLocalTime().toString("yyyy-MM-dd");
    }
        default: return {};
    }
}
QVariant HistoryModel::headerData(int section, Qt::Orientation o, int role) const {
    if (o == Qt::Horizontal && role == Qt::DisplayRole) {
        static const QStringList headers = {tr("提交图"), tr("提交信息"), tr("作者"), tr("哈希"), tr("时间")};
        if (section >= 0 && section < headers.size()) return headers[section];
    }
    return {};
}
void HistoryModel::setBranchLabels(const QHash<QString,QStringList> &labels){
    branchLabels_=labels;
    if(!rows_.isEmpty())emit dataChanged(index(0,1),index(rows_.size()-1,1),{BranchLabelsRole,Qt::ToolTipRole});
}
void HistoryModel::clear() {
    beginResetModel();
    rows_.clear(); graph_.clear(); lanes_.clear(); seen_.clear(); widest_ = 1; degraded_ = false;
    endResetModel();
}
GraphRow HistoryModel::layout(const gitdock::v1::Revision &r) {
    const auto oid = s(r.oid());
    GraphRow row;
    if (degraded_) { row.degraded = true; return row; }
    const auto old = lanes_;
    int n = lanes_.indexOf(oid);
    if (n < 0) {
        n = lanes_.size();
        if (n >= LaneLimit) { degraded_ = true; row.degraded = true; return row; }
        lanes_.append(oid);
    }
    row.node = n;
    lanes_.removeAt(n);
    // Prefer the first parent in the current lane; deduplicate existing lanes.
    int insertAt = std::min(n, static_cast<int>(lanes_.size()));
    for (const auto &p : r.parents()) {
        const auto parent = s(p);
        if (!lanes_.contains(parent)) {
            if (lanes_.size() >= LaneLimit) {
                degraded_ = true; row.degraded = true; lanes_.clear(); return row;
            }
            lanes_.insert(insertAt++, parent);
        }
    }
    for (int i = 0; i < old.size(); ++i) {
        if (old[i] == oid) row.edges.append({i, -1});
        else {
            const auto below = lanes_.indexOf(old[i]);
            if (below >= 0) row.edges.append({i, below});
        }
    }
    for (const auto &p : r.parents()) {
        const auto below = lanes_.indexOf(s(p));
        if (below >= 0) row.edges.append({-1, below});
    }
    widest_ = std::max({widest_, n+1, static_cast<int>(lanes_.size())});
    return row;
}
bool HistoryModel::append(const gitdock::v1::HistoryBatch &batch) {
    // Check the entire page before notifying views or changing pending lanes.
    if (batch.revisions_size() > 200 || rows_.size() + batch.revisions_size() > Limit) return false;
    if (batch.revisions_size() == 0) return true;
    const auto width = rows_.isEmpty() ? batch.revisions(0).oid().size() : rows_.first().oid().size();
    if (width != 40 && width != 64) return false;
    QSet<QString> next;
    next.reserve(batch.revisions_size());
    for (const auto &r : batch.revisions()) {
        if (!validOid(r.oid(), width)) return false;
        const auto oid = s(r.oid());
        if (seen_.contains(oid) || next.contains(oid)) return false;
        next.insert(oid);
        // Git's --topo-order puts each child before its parents. A parent
        // already emitted (or the row itself) would create a phantom lane.
        for (const auto &p : r.parents()) {
            if (!validOid(p, width)) return false;
            const auto parent = s(p);
            if (seen_.contains(parent) || next.contains(parent)) return false;
        }
    }
    int start = rows_.size();
    beginInsertRows({}, start, start + batch.revisions_size() - 1);
    for (const auto &r : batch.revisions()) { graph_.append(layout(r)); rows_.append(r); }
    seen_.unite(next);
    endInsertRows();
    return true;
}
int HistoryModel::nextMatch(const QString &needle, int after) const {
    if (needle.isEmpty() || rows_.isEmpty()) return -1;
    for (int offset = 1; offset <= rows_.size(); ++offset) {
        const int i = (std::max(-1, after) + offset) % rows_.size();
        const auto &r = rows_[i];
        if (s(r.subject()).contains(needle, Qt::CaseInsensitive) ||
            s(r.author()).contains(needle, Qt::CaseInsensitive) ||
            s(r.oid()).contains(needle, Qt::CaseInsensitive)) return i;
    }
    return -1;
}
void GraphDelegate::paint(QPainter *p, const QStyleOptionViewItem &opt, const QModelIndex &idx) const {
    QStyleOptionViewItem option(opt);
    initStyleOption(&option, idx);
    option.text.clear();
    QApplication::style()->drawControl(QStyle::CE_ItemViewItem, &option, p);
    const auto *model = qobject_cast<const HistoryModel *>(idx.model());
    const auto *row = model ? model->graph(idx.row()) : nullptr;
    if (!row) return;
    p->save(); p->setClipRect(opt.rect); p->setRenderHint(QPainter::Antialiasing);
    if (row->degraded) {
        p->setPen(QColor("#53637F")); p->drawText(opt.rect, Qt::AlignCenter, QStringLiteral("…"));
        p->restore(); return;
    }
    auto x = [&](int lane) { return opt.rect.left() + 16.0 + 14.0 * lane; };
    const double y0 = opt.rect.top(), y1 = opt.rect.bottom()+1.0, ym = (y0+y1)/2.0;
    for (auto e : row->edges) {
        auto a = e.first < 0 ? row->node : e.first, b = e.second < 0 ? row->node : e.second;
        const double sy = e.first < 0 ? ym : y0, ey = e.second < 0 ? ym : y1;
        QPainterPath path(QPointF(x(a), sy));
        path.cubicTo(x(a),(sy+ey)/2,x(b),(sy+ey)/2,x(b),ey);
        p->setPen(QPen(color(e.second < 0 ? a : b), 2)); p->drawPath(path);
    }
    p->setBrush(Qt::white); p->setPen(QPen(color(row->node), 2.5));
    p->drawEllipse(QPointF(x(row->node), ym), 5.5, 5.5);
    p->restore();
}

void HistorySubjectDelegate::paint(QPainter *p,const QStyleOptionViewItem &opt,const QModelIndex &idx)const{
    const auto labels=idx.data(HistoryModel::BranchLabelsRole).toStringList();
    if(labels.isEmpty()){QStyledItemDelegate::paint(p,opt,idx);return;}
    QStyleOptionViewItem option(opt);initStyleOption(&option,idx);option.text.clear();
    QApplication::style()->drawControl(QStyle::CE_ItemViewItem,&option,p);
    p->save();p->setClipRect(opt.rect);p->setRenderHint(QPainter::Antialiasing);
    const QFontMetrics metrics(opt.font);int x=opt.rect.left()+8;
    const int right=opt.rect.right()-8, height=std::min(opt.rect.height()-8,metrics.height()+8);
    int shown=0;
    for(const auto &branch:labels){
        if(shown==2||right-x<100)break;
        const auto badge=metrics.elidedText(branch,Qt::ElideRight,std::min(130,std::max(35,(right-x)/3)));
        const int width=metrics.horizontalAdvance(badge)+12;
        QRect box(x,opt.rect.center().y()-height/2,width,height);
        p->setPen(QColor("#96B0F2"));p->setBrush(QColor("#E5EEFF"));p->drawRoundedRect(box,4,4);
        p->setPen(QColor("#164FEB"));p->drawText(box,Qt::AlignCenter,badge);x+=width+6;++shown;
    }
    p->setPen(opt.palette.color((opt.state&QStyle::State_Selected)?QPalette::HighlightedText:QPalette::Text));
    const auto subject=metrics.elidedText(idx.data(Qt::DisplayRole).toString(),Qt::ElideRight,std::max(0,right-x));
    p->drawText(QRect(x,opt.rect.top(),std::max(0,right-x),opt.rect.height()),Qt::AlignVCenter|Qt::AlignLeft,subject);p->restore();
}
