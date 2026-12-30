#pragma once
#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QApplication>
#include <QComboBox>
#include <QDebug>
#include <QDir>
#include <QFileInfo>
#include <QFontDatabase>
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
inline bool hasRealGlyphs(const QFont &font,const QString &text,QSet<QString> *resolvedFamilies=nullptr){
    if(text.isEmpty())return false;
    QTextLayout layout(text,font);
    layout.beginLayout();auto line=layout.createLine();
    if(!line.isValid()){layout.endLayout();return false;}
    line.setLineWidth(100000);layout.endLayout();
    if(line.textLength()!=text.size())return false;
    const auto runs=layout.glyphRuns(-1,-1,QTextLayout::RetrieveGlyphIndexes|QTextLayout::RetrieveStringIndexes);
    QSet<qsizetype> covered;QSet<QString> actualFamilies;
    for(const auto &run:runs){
        const auto glyphs=run.glyphIndexes();const auto indices=run.stringIndexes();const auto raw=run.rawFont();
        if(!raw.isValid()||glyphs.isEmpty()||glyphs.size()!=indices.size())return false;
        actualFamilies.insert(raw.familyName());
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
    if(resolvedFamilies)*resolvedFamilies=actualFamilies;
    return !covered.isEmpty();
}
// Source-test-only. Qt's offscreen backend may not resolve its generic
// "Sans Serif" default through QT_QPA_FONTDIR alone on Windows. The runner
// has already made bounded, SHA-256 checked copies of local installed fonts;
// register these exact names in this process and select an observed usable
// family. No installed-app theme, system font installation or package change.
inline bool configureWindowsOffscreenFixtureFonts(QApplication &app){
#if defined(Q_OS_WIN)
    if(qEnvironmentVariableIsEmpty("GITDOCK_COMMON_SOURCE_CAPTURE")||app.platformName()!=QStringLiteral("offscreen"))return true;
    const QFileInfo configured(qEnvironmentVariable("QT_QPA_FONTDIR"));
    const QFileInfo temp(qEnvironmentVariable("RUNNER_TEMP"));
    const auto directory=configured.canonicalFilePath(),parent=temp.canonicalFilePath();
    const auto relative=QDir(parent).relativeFilePath(directory);
    if(!configured.isAbsolute()||!configured.isDir()||configured.isSymLink()||!temp.isAbsolute()||!temp.isDir()||temp.isSymLink()||directory.isEmpty()||parent.isEmpty()||
       !relative.startsWith(QStringLiteral("gitdock-offscreen-fonts-"))||relative.contains('/')||relative.contains('\\')){
        qWarning()<<"Source fixture refused: invalid runner-local font directory";return false;
    }
    const QStringList cjk={"msyh.ttc","msyhbd.ttc","msyhl.ttc","simsun.ttc","simsunb.ttf","simhei.ttf","simkai.ttf","simfang.ttf","Deng.ttf","Dengb.ttf","Dengl.ttf","msjh.ttc","msjhbd.ttc","msjhl.ttc","NotoSansCJK-Regular.ttc","NotoSansCJK-Bold.ttc","NotoSansSC-Regular.ttf","NotoSansSC-Bold.ttf"};
    const QStringList latin={"segoeui.ttf","segoeuib.ttf","segoeuisl.ttf","segoeuii.ttf","arial.ttf","arialbd.ttf","ariali.ttf","consola.ttf","consolab.ttf","cour.ttf","courbd.ttf"};
    QStringList registeredCjk;
    int observedCjk=0;
    for(const auto &name:cjk+latin){
        const QFileInfo input(QDir(directory).filePath(name));
        if(!input.exists())continue;
        if(!input.isFile()||input.isSymLink()||input.size()<=0||input.size()>128*1024*1024||input.canonicalFilePath()!=QDir(directory).filePath(name)){
            qWarning().noquote()<<"Source fixture refused unexpected font file:" << name;return false;
        }
        const bool han=cjk.contains(name);if(han)++observedCjk;
        const int id=QFontDatabase::addApplicationFont(input.canonicalFilePath());
        const auto families=id>=0?QFontDatabase::applicationFontFamilies(id):QStringList{};
        qInfo().noquote()<<"Source fixture local font registration:" << name << "id" << id << "families" << families.join(", ");
        if(han)registeredCjk.append(families);
    }
    if(!observedCjk){qWarning()<<"Source fixture refused: no runner-local CJK font files";return false;}
    // Some backends enumerate local fonts but refuse duplicate application
    // registration. Only actual database families and actual shaped runs
    // may qualify; never accept a guessed family or a successful register ID.
    QStringList candidates=registeredCjk;
    candidates.append(QFontDatabase::families(QFontDatabase::SimplifiedChinese));
    candidates.append(QFontDatabase::families(QFontDatabase::TraditionalChinese));
    candidates.removeDuplicates();
    const auto original=app.font();
    for(const auto &family:candidates){
        if(family.isEmpty()||family==QStringLiteral("Sans Serif"))continue;
        QFont normal=original;normal.setFamilies({family});normal.setStyleName(QString());normal.setPointSize(11);normal.setWeight(QFont::Normal);
        QFont bold=normal;bold.setWeight(QFont::Bold);
        QSet<QString> normalActual,boldActual;
        if(!hasRealGlyphs(normal,sample(),&normalActual)||!hasRealGlyphs(bold,sample(),&boldActual))continue;
        if(normalActual.contains(QString())||boldActual.contains(QString()))continue;
        // Require the selected candidate itself to participate in both
        // shaped runs, not just fallback to an unrelated generic font.
        const auto participates=[&](const QSet<QString> &runs){for(const auto &name:runs)if(name.compare(family,Qt::CaseInsensitive)==0)return true;return false;};
        if(!participates(normalActual)||!participates(boldActual))continue;
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
        // Also provide the same verified Han family for explicit widget
        // font families (for example fixed-width views).
        QFontDatabase::addApplicationFallbackFontFamily(QChar::Script_Han,family);
#endif
        app.setFont(normal);
        QFont appBold=app.font();appBold.setWeight(QFont::Bold);
        if(!hasRealGlyphs(app.font(),sample())||!hasRealGlyphs(appBold,sample())){
            app.setFont(original);
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
            QFontDatabase::removeApplicationFallbackFontFamily(QChar::Script_Han,family);
#endif
            continue;
        }
        qInfo().noquote()<<"Source fixture verified offscreen font:" << family
            << "normal actual" << QStringList(normalActual.values()).join(", ")
            << "bold actual" << QStringList(boldActual.values()).join(", ");
        return true;
    }
    qWarning().noquote()<<"Source fixture refused: no real normal/bold CJK glyph-run family among" << candidates.join(", ");
    return false;
#else
    Q_UNUSED(app);return true;
#endif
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
