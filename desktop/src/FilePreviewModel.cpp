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
    if(!i.isValid()||i.row()<0||i.row()>=rows_.size()||i.column()<0||i.column()>=columnCount()) return -1;
    const auto &row=rows_[i.row()];
    if(!split_) return row.before>=0?row.before:row.after;
    return i.column()<2?row.before:row.after;
}
QVariant FilePreviewModel::data(const QModelIndex &i,int role) const {
    const int n=at(i);if(n<0)return {};
    const auto &v=edits_[n];
    const bool code=split_?(i.column()==1||i.column()==3):i.column()==2;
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
    const QStringList headers=split_?QStringList{tr("原行"),tr("原版本"),tr("新行"),tr("新版本")}:
        QStringList{tr("原行"),tr("新行"),tr("差异内容")};
    return section>=0&&section<headers.size()?QVariant(headers[section]):QVariant();
}
void FilePreviewModel::clear(){beginResetModel();edits_.clear();rows_.clear();snapshot_.clear();total_=0;endResetModel();}
void FilePreviewModel::rebuild(){
    rows_.clear();
    if(!split_) {
        for(int n=0;n<edits_.size();++n){const auto &v=edits_[n];if(!hide_||!v.whitespace_only_hunk())rows_.append(v.added()?Row{-1,n}:Row{n,-1});}
        return;
    }
    // A replacement hunk can cross page boundaries; pair by the two side
    // ordinals within that hunk, never by matching display strings.
    quint32 hunk=0;int start=0;bool first=true;
    for(int n=0;n<edits_.size();++n){
        const auto &v=edits_[n];if(hide_&&v.whitespace_only_hunk())continue;
        if(first||v.hunk()!=hunk){start=rows_.size();hunk=v.hunk();first=false;}
        const int target=start+static_cast<int>(v.ordinal());
        while(rows_.size()<=target)rows_.append(Row{});
        if(v.added())rows_[target].after=n;else rows_[target].before=n;
    }
}
bool FilePreviewModel::append(const gitdock::v1::FilePreview &p){
    using namespace gitdock::v1;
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
    for(const auto &v:p.lines())edits_.append(v);rebuild();endResetModel();return true;
}
void FilePreviewModel::setLayout(bool split,bool hideWhitespace){
    if(split_==split&&hide_==hideWhitespace)return;
    beginResetModel();split_=split;hide_=hideWhitespace;rebuild();endResetModel();
}
std::optional<FilePreviewModel::Anchor> FilePreviewModel::anchor(const QModelIndex &i) const{
    const auto n=at(i);if(n<0)return std::nullopt;const auto &v=edits_[n];return Anchor{v.hunk(),v.ordinal(),v.added()};
}
QModelIndex FilePreviewModel::locate(const Anchor &a) const{
    for(int row=0;row<rows_.size();++row){const auto n=a.added?rows_[row].after:rows_[row].before;
        if(n>=0){const auto &v=edits_[n];if(v.hunk()==a.hunk&&v.ordinal()==a.ordinal)return index(row,split_?(a.added?3:1):2);}}
    return {};
}
