#pragma once
#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QApplication>
#include <QComboBox>
#include <QDebug>
#include <QGlyphRun>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QRawFont>
#include <QSet>
#include <QTextEdit>
#include <QTextLayout>
#include <QWidget>

// Only a source fixture precondition. Test the real platform-resolved shaped
// runs, not a requested family, QFontMetrics width, or generated pixels.
namespace SourceCaptureGlyphs {
inline QString sample(){
    return QStringLiteral("GitDock 0123456789 仓库提交分支恢复设置确认文件历史对照");
}
inline bool hasRealGlyphs(const QFont &font,const QString &text){
    if(text.isEmpty())return false;
    QTextLayout layout(text,font);
    layout.beginLayout();auto line=layout.createLine();
    if(!line.isValid()){layout.endLayout();return false;}
    line.setLineWidth(100000);layout.endLayout();
    if(line.textLength()!=text.size())return false;
    const auto runs=layout.glyphRuns(-1,-1,QTextLayout::RetrieveGlyphIndexes|QTextLayout::RetrieveStringIndexes);
    QSet<qsizetype> covered;
    for(const auto &run:runs){
        const auto glyphs=run.glyphIndexes();const auto indices=run.stringIndexes();const auto raw=run.rawFont();
        if(!raw.isValid()||glyphs.isEmpty()||glyphs.size()!=indices.size())return false;
        for(qsizetype i=0;i<glyphs.size();++i){
            const auto source=indices.at(i);
            if(source<0||source>=text.size()||glyphs.at(i)==0)return false;
            const auto at=source;
            if(!text.at(at).isSpace()){
                if(!raw.supportsCharacter(text.at(at)))return false;
                covered.insert(at);
            }
        }
    }
    for(qsizetype i=0;i<text.size();++i)if(!text.at(i).isSpace()&&!covered.contains(i))return false;
    return !covered.isEmpty();
}
inline bool captureFonts(const QWidget *dialog){
    if(!dialog||!dialog->isVisible())return false;
    // The themed application and the real visible text controls can have
    // different resolved families, sizes and weights (including code views).
    // Probe each distinct effective font once per real capture.
    QSet<QString> seen;
    const auto check=[&](const QFont &font,const char *kind){
        if(seen.contains(font.key()))return true;
        seen.insert(font.key());
        if(hasRealGlyphs(font,sample()))return true;
        qWarning().noquote()<<"Source visual capture refused: actual glyph-run coverage missing for"<<kind<<font.family()<<font.styleName();
        return false;
    };
    if(!check(QApplication::font(),"application")||!check(dialog->font(),"visible source window"))return false;
    for(auto *widget:dialog->findChildren<QWidget*>()){
        if(!widget->isVisibleTo(dialog))continue;
        if(qobject_cast<QLabel*>(widget)||qobject_cast<QAbstractButton*>(widget)||qobject_cast<QAbstractItemView*>(widget)||
           qobject_cast<QLineEdit*>(widget)||qobject_cast<QComboBox*>(widget)||qobject_cast<QTextEdit*>(widget)||
           qobject_cast<QPlainTextEdit*>(widget)||qobject_cast<QAbstractSpinBox*>(widget)){
            if(!check(widget->font(),widget->metaObject()->className()))return false;
        }
    }
    return true;
}
}
