#include "FilePreviewModel.h"
#include <QColor>
#include <QFontDatabase>
#include <QStringList>
#include <algorithm>

namespace {
QString display(const gitdock::v1::FilePreviewLine &line) {
    using namespace gitdock::v1;
    if (line.kind()==PREVIEW_MASKED) return QObject::tr("[敏感内容已隐藏]");
    if (line.kind()==PREVIEW_NON_UTF8) return QObject::tr("[非 UTF-8 内容，不显示原始字节]");
    return QString::fromUtf8(line.display_text().data(),static_cast<qsizetype>(line.display_text().size()));
}
QString ending(const gitdock::v1::FilePreviewLine &line) {
    using namespace gitdock::v1;
    switch(line.ending()) {
    case PREVIEW_LF:return QStringLiteral("LF");
    case PREVIEW_CRLF:return QStringLiteral("CRLF");
    case PREVIEW_NO_FINAL_NEWLINE:return QObject::tr("无末尾换行");
    default:return QStringLiteral("—");
    }
}
}
int FilePreviewModel::rowCount(const QModelIndex &p) const {return p.isValid()?0:rows_.size();}
int FilePreviewModel::columnCount(const QModelIndex &p) const {return p.isValid()?0:split_?4:3;}
int FilePreviewModel::at(const QModelIndex &i) const {
    if(!i.isValid()||i.model()!=this||i.row()<0||i.row()>=rows_.size()||i.column()<0||i.column()>=columnCount()) return -1;
    const auto &row=rows_[i.row()];
    if(!split_) return row.before>=0?row.before:row.after;
    return i.column()<2?row.before:row.after;
}
bool FilePreviewModel::codeColumn(int column) const {
    return split_ ? (column==1 || column==3) : column==2;
}
Qt::ItemFlags FilePreviewModel::flags(const QModelIndex &i) const {
    auto result=QAbstractTableModel::flags(i);
    if(unstage_ && !review_ && !suspended_ && codeColumn(i.column()) && at(i)>=0) result|=Qt::ItemIsUserCheckable;
    return result;
}
bool FilePreviewModel::setData(const QModelIndex &i,const QVariant &value,int role) {
    const int n=at(i);
    if(!unstage_ || review_ || suspended_ || n<0 || role!=Qt::CheckStateRole || !codeColumn(i.column())) return false;
    bool ok=false;
    const int state=value.toInt(&ok);
    if(!ok || (state!=Qt::Checked && state!=Qt::Unchecked)) return false;
    const bool changed=state==Qt::Checked ? checked_.insert(n).second : checked_.erase(n)!=0;
    if(changed) {
        emit dataChanged(i,i,{Qt::CheckStateRole});
        emit checksChanged();
    }
    return true;
}
QVariant FilePreviewModel::data(const QModelIndex &i,int role) const {
    const int n=at(i);if(n<0)return {};
    const auto &v=edits_[n];
    const bool code=codeColumn(i.column());
    if(role==Qt::CheckStateRole && code && unstage_ && !review_) return checked_.count(n)?Qt::Checked:Qt::Unchecked;
    if(role==Qt::BackgroundRole) return QColor(v.added()?"#ECFDF3":"#FFF1F2");
    if(role==Qt::ForegroundRole) return QColor(v.added()?"#08663F":"#A22C40");
    if(role==Qt::FontRole && code) return QFontDatabase::systemFont(QFontDatabase::FixedFont);
    if(role==Qt::ToolTipRole && code) {
        // Tooltip renders only the same masked and truncated presentation.
        return QStringLiteral("<qt>%1 · %2</qt>").arg(display(v).toHtmlEscaped(),ending(v).toHtmlEscaped());
    }
    if(role!=Qt::DisplayRole) return {};
    if(!code) {
        if(!split_ && i.column()!=(v.added()?1:0)) return {};
        return QString::number(v.source_line());
    }
    return (v.added()?QStringLiteral("+ "):QStringLiteral("− "))+display(v)+
        (v.truncated()?QStringLiteral("…"):QString())+
        (v.ending()==gitdock::v1::PREVIEW_NO_FINAL_NEWLINE?QObject::tr("  [无末尾换行]"):QString());
}
QVariant FilePreviewModel::headerData(int section,Qt::Orientation orientation,int role) const {
    if(orientation!=Qt::Horizontal||role!=Qt::DisplayRole)return {};
    if(unstage_) {
        const QStringList labels=split_?QStringList{tr("索引行"),tr("− 从索引移除"),tr("HEAD 行"),tr("+ 从 HEAD 恢复")}:
            QStringList{tr("索引行"),tr("HEAD 行"),tr("− 从索引移除 / + 从 HEAD 恢复")};
        return section>=0&&section<labels.size()?QVariant(labels[section]):QVariant();
    }
    const QStringList headers=split_?QStringList{tr("原行"),tr("原版本"),tr("新行"),tr("新版本")}:
        QStringList{tr("原行"),tr("新行"),tr("差异内容")};
    return section>=0&&section<headers.size()?QVariant(headers[section]):QVariant();
}
void FilePreviewModel::clear(bool unstage) {
    beginResetModel();
    edits_.clear(); rows_.clear(); snapshot_.clear(); total_=0;
    tree_.clear(); path_.clear(); checked_.clear(); unstage_=unstage; review_=false; suspended_=false;
    endResetModel();
}
void FilePreviewModel::clearChecks() {
    if(suspended_ || checked_.empty()) return;
    checked_.clear();
    if(review_) setLayout(split_,hide_,false);
    else if(rowCount()) emit dataChanged(index(0,0),index(rowCount()-1,columnCount()-1),{Qt::CheckStateRole});
    emit checksChanged();
}
std::optional<FilePreviewModel::HunkSelection> FilePreviewModel::hunkSelection(const QModelIndex &i) const {
    const int n=at(i);
    if(!unstage_ || review_ || suspended_ || n<0) return std::nullopt;
    const auto hunk=edits_[n].hunk();
    int first=n, end=n+1;
    while(first>0 && edits_[first-1].hunk()==hunk) --first;
    while(end<edits_.size() && edits_[end].hunk()==hunk) ++end;
    // The next hunk or the end of the entire stream proves completeness.
    const bool complete=end<edits_.size() || static_cast<quint32>(end)==total_;
    const auto count=std::distance(checked_.lower_bound(first),checked_.lower_bound(end));
    return HunkSelection{first,end,static_cast<int>(count),complete};
}
bool FilePreviewModel::toggleHunk(const QModelIndex &i) {
    const auto h=hunkSelection(i);
    if(!h || !h->complete) return false;
    if(h->checked==h->end-h->first) {
        checked_.erase(checked_.lower_bound(h->first),checked_.lower_bound(h->end));
    } else {
        for(int n=h->first;n<h->end;++n) checked_.insert(n);
    }
    emit dataChanged(index(0,0),index(rowCount()-1,columnCount()-1),{Qt::CheckStateRole});
    emit checksChanged();
    return true;
}
FilePreviewModel::Selection FilePreviewModel::selection() const {
    Selection counts;
    for(int n:checked_) {
        const auto &line=edits_[n];
        if(line.added()) ++counts.restored; else ++counts.removed;
        if(!review_ && hide_ && line.whitespace_only_hunk()) ++counts.hidden;
        if(line.kind()!=gitdock::v1::PREVIEW_TEXT || line.truncated() || line.escaped_controls()) ++counts.limited;
    }
    return counts;
}
bool FilePreviewModel::fillDraft(gitdock::v1::UnstageDraftQuery &q) const {
    using Edit=gitdock::v1::UnstageEdit;
    if(!unstage_ || suspended_ || checked_.empty() || q.tree_id()!=tree_ || q.path_key()!=path_ ||
       q.snapshot_id()!=snapshot_ || q.staged_snapshot_id().size()!=64 || q.selected_size()) return false;
    for(int n:checked_) {
        const auto &line=edits_[n];
        auto *anchor=q.add_selected();
        anchor->set_hunk(line.hunk());
        anchor->set_side(line.added()?Edit::RESTORE_HEAD:Edit::REMOVE_INDEX);
        anchor->set_ordinal(line.ordinal());
    }
    return true;
}
bool FilePreviewModel::suspendDraft() {
    if(!unstage_ || snapshot_.empty() || edits_.isEmpty()) return false;
    if(suspended_) return true;
    suspended_=true;
    if(rowCount()) emit dataChanged(index(0,0),index(rowCount()-1,columnCount()-1),{Qt::CheckStateRole});
    return true;
}
bool FilePreviewModel::resumeDraft(const gitdock::v1::UnstageRechecked &result) {
    const auto &q=result.previous();
    const auto &next=result.snapshot_id();
    if(!suspended_ || !result.has_previous() || q.tree_id()!=tree_ || q.path_key()!=path_ ||
       q.previous_snapshot_id()!=snapshot_ || q.shown()!=static_cast<quint32>(edits_.size()) ||
       q.total()!=total_ || next.size()!=64 || next==snapshot_ ||
       next.find_first_not_of("0123456789abcdef")!=std::string::npos ||
       next.find_first_not_of('0')==std::string::npos) return false;
    // Only the capability changes. Edit identity, selection, filters and scroll
    // position still belong to the comparison the core has just reproduced.
    snapshot_=next;
    suspended_=false;
    if(rowCount()) emit dataChanged(index(0,0),index(rowCount()-1,columnCount()-1),{Qt::CheckStateRole});
    return true;
}
void FilePreviewModel::rebuild(){
    rows_.clear();
    if(!split_) {
        for(int n=0;n<edits_.size();++n) {
            const auto &v=edits_[n];
            if(review_ ? !checked_.count(n) : hide_ && v.whitespace_only_hunk()) continue;
            rows_.append(v.added()?Row{-1,n}:Row{n,-1});
        }
        return;
    }
    // A replacement hunk can cross page boundaries; pair by the two side
    // ordinals within that hunk, never by matching display strings.
    quint32 hunk=0;int start=0;bool first=true;
    for(int n=0;n<edits_.size();++n){
        const auto &v=edits_[n];if(!review_&&hide_&&v.whitespace_only_hunk())continue;
        if(first||v.hunk()!=hunk){start=rows_.size();hunk=v.hunk();first=false;}
        const int target=start+static_cast<int>(v.ordinal());
        while(rows_.size()<=target)rows_.append(Row{});
        if(v.added())rows_[target].after=n;else rows_[target].before=n;
    }
    // Pair original ordinals first. Filtering before pairing would align
    // unrelated lines when only one side of a replacement was selected.
    if(review_) {
        for(auto &row:rows_) {
            if(!checked_.count(row.before)) row.before=-1;
            if(!checked_.count(row.after)) row.after=-1;
        }
        rows_.removeIf([](const Row &row){return row.before<0 && row.after<0;});
    }
}
bool FilePreviewModel::append(const gitdock::v1::FilePreview &p){
    using namespace gitdock::v1;
    if(suspended_) return false;
    if(unstage_ && (p.cached_page() || !p.base_oid().empty() || p.tree_id().empty() || !p.has_change() ||
        p.change().path_key().empty() || p.change().path_key().size()>4096 ||
        p.change().path_key().find('\0')!=std::string::npos ||
        (!snapshot_.empty() && (tree_!=p.tree_id() || path_!=p.change().path_key())))) return false;
    if(p.metadata_only()||p.snapshot_id().size()!=64||p.total_edits()>Limit||p.total_edits()==0||
       p.offset()!=static_cast<quint32>(edits_.size())||p.lines_size()==0||p.lines_size()>200||
       p.next_offset()!=p.offset()+static_cast<quint32>(p.lines_size())||p.next_offset()>p.total_edits()||
       (!snapshot_.empty()&&(snapshot_!=p.snapshot_id()||total_!=p.total_edits())))return false;
    const FilePreviewLine *prev=edits_.isEmpty()?nullptr:&edits_.back();
    for(const auto &v:p.lines()){
        if(v.source_line()==0||v.source_line()>100000||v.hunk()>=Limit||v.ordinal()>=Limit||
           v.display_text().size()>1024||v.kind()<PREVIEW_TEXT||v.kind()>PREVIEW_NON_UTF8||
           v.ending()<PREVIEW_LF||v.ending()>PREVIEW_NO_FINAL_NEWLINE||
           (v.kind()!=PREVIEW_TEXT&&!v.display_text().empty()))return false;
        if(!prev){if(v.hunk()!=0||v.ordinal()!=0)return false;}
        else if(v.hunk()==prev->hunk()){
            if(v.whitespace_only_hunk()!=prev->whitespace_only_hunk())return false;
            if(v.added()==prev->added()) {if(v.ordinal()!=prev->ordinal()+1||v.source_line()!=prev->source_line()+1)return false;}
            else if(!v.added()||v.ordinal()!=0)return false;
        }else if(v.hunk()!=prev->hunk()+1||v.ordinal()!=0)return false;
        prev=&v;
    }
    beginResetModel();snapshot_=p.snapshot_id();total_=p.total_edits();
    if(unstage_) { tree_=p.tree_id(); path_=p.change().path_key(); }
    for(const auto &v:p.lines())edits_.append(v);rebuild();endResetModel();return true;
}
void FilePreviewModel::setLayout(bool split,bool hideWhitespace,bool review){
    review=review && unstage_ && !checked_.empty();
    if(split_==split&&hide_==hideWhitespace&&review_==review)return;
    beginResetModel();split_=split;hide_=hideWhitespace;review_=review;rebuild();endResetModel();
}
std::optional<FilePreviewModel::Anchor> FilePreviewModel::anchor(const QModelIndex &i) const{
    const auto n=at(i);if(n<0)return std::nullopt;const auto &v=edits_[n];return Anchor{v.hunk(),v.ordinal(),v.added()};
}
QModelIndex FilePreviewModel::locate(const Anchor &a) const{
    for(int row=0;row<rows_.size();++row){const auto n=a.added?rows_[row].after:rows_[row].before;
        if(n>=0){const auto &v=edits_[n];if(v.hunk()==a.hunk&&v.ordinal()==a.ordinal)return index(row,split_?(a.added?3:1):2);}}
    return {};
}
