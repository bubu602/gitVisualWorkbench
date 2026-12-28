#include "WorkspaceInventory.h"

#include <QCoreApplication>
#include <algorithm>

namespace {
using namespace gitdock::v1;
using File = TrackedFilesModel::File;
using Entry = TrackedFilesModel::Entry;
QString tr(const char *s) { return QCoreApplication::translate("WorkspaceInventory", s); }
QString modeText(quint32 mode) { return mode ? QString::number(mode, 8) : QStringLiteral("—"); }
bool regular(quint32 mode) { return mode == 0100644 || mode == 0100755; }
bool oidValid(const std::string &oid, int length, bool missing = false) {
    return oid.size() == size_t(length) && oid.find_first_not_of("0123456789abcdef") == std::string::npos &&
        (oid.find_first_not_of('0') == std::string::npos) == missing;
}
bool validObject(quint32 mode, const std::string &oid, int length) {
    return (regular(mode) || mode == 0120000 || mode == 0160000 || mode == 0) &&
        oidValid(oid, length, mode == 0);
}
bool validChange(const StagedFile &f, int length) {
    if (!validObject(f.old_mode(), f.old_oid(), length) || !validObject(f.new_mode(), f.new_oid(), length))
        return false;
    switch (f.kind()) {
    case STAGED_ADDED: return !f.old_mode() && f.new_mode();
    case STAGED_DELETED: return f.old_mode() && !f.new_mode();
    case STAGED_MODIFIED:
    case STAGED_TYPE_CHANGED: return f.old_mode() && f.new_mode();
    case STAGED_UNMERGED: return !f.new_mode();
    default: return false;
    }
}
QString stagedLabel(StagedChangeKind kind) {
    switch (kind) {
    case STAGED_ADDED: return tr("新增");
    case STAGED_DELETED: return tr("删除");
    case STAGED_MODIFIED: return tr("修改");
    case STAGED_TYPE_CHANGED: return tr("类型变化");
    case STAGED_UNMERGED: return tr("冲突");
    default: return {};
    }
}
bool exceptionDetails(const IndexException &info, int length, File &row) {
    if (info.stages_size() < 1 || info.stages_size() > 3) return false;
    row.entry = Entry::Special;
    if (info.kind() == INDEX_CONFLICT) {
        row.category = tr("未合并");
        row.staged = tr("冲突");
        row.conflict = true;
        row.mode = QStringLiteral("—");
        row.oid = tr("%1 个阶段").arg(info.stages_size());
        const QString labels[] = {{}, tr("阶段 1 · 基准"), tr("阶段 2 · 我方"), tr("阶段 3 · 对方")};
        quint32 last = 0;
        for (const auto &s : info.stages()) {
            if (s.stage() <= last || s.stage() > 3 || !s.mode() || !validObject(s.mode(), s.oid(), length))
                return false;
            if (!row.note.isEmpty()) row.note += u'\n';
            row.note += QStringLiteral("%1  %2  %3").arg(labels[s.stage()], modeText(s.mode()), QString::fromStdString(s.oid()));
            last = s.stage();
        }
        return true;
    }
    const auto &s = info.stages(0);
    if (info.stages_size() != 1 || s.stage() || !s.mode() || !validObject(s.mode(), s.oid(), length))
        return false;
    row.mode = modeText(s.mode());
    row.oid = QString::fromStdString(s.oid());
    if ((s.mode() == 0120000) != (info.kind() == INDEX_SYMLINK) ||
        (s.mode() == 0160000) != (info.kind() == INDEX_SUBMODULE)) return false;
    switch (info.kind()) {
    case INDEX_SYMLINK: row.category = tr("符号链接"); break;
    case INDEX_SUBMODULE: row.category = tr("子模块"); break;
    case INDEX_INTENT_TO_ADD: row.category = tr("意向添加"); break;
    case INDEX_SKIP_WORKTREE: row.category = tr("跳过工作树"); break;
    case INDEX_ASSUME_UNCHANGED: row.category = tr("假定未更改"); break;
    case INDEX_OTHER_FLAGS: row.category = tr("特殊索引标记"); break;
    default: return false;
    }
    row.note = tr("%1 · 仅显示索引记录，未检查工作树。").arg(row.category);
    if (info.kind() == INDEX_INTENT_TO_ADD) {
        row.staged = tr("无暂存内容");
        row.note = tr("意向添加只保留索引占位，文件内容尚未暂存。");
    } else {
        row.headMode = row.mode;
        row.headOid = row.oid;
    }
    return true;
}
}

std::optional<WorkspaceInventory> WorkspaceInventory::merge(const StagedList &staged,
    const TrackedList &tracked, int length) {
    if ((length != 40 && length != 64) || staged.tree_id() != tracked.tree_id() ||
        !oidValid(staged.snapshot_id(), 64) || staged.snapshot_id() != tracked.staged_snapshot_id() ||
        staged.files_size() > 1000 || tracked.files_size() > 4096 ||
        tracked.excluded_paths() > 4096u - unsigned(tracked.files_size()) ||
        unsigned(tracked.exceptions_size()) > tracked.excluded_paths() ||
        tracked.renames_size() > staged.files_size() / 2 || tracked.untracked_size() > 1000 ||
        (!tracked.untracked_checked() && tracked.untracked_size()) ||
        (tracked.untracked_checked() && !tracked.untracked_available()) ||
        (tracked.untracked_available() && tracked.excluded_paths()) ||
        (tracked.status_limit() && !tracked.preview_available()) || tracked.status_limit() > 16)
        return std::nullopt;

    WorkspaceInventory out;
    out.omitted = int(tracked.excluded_paths()) - tracked.exceptions_size();
    QHash<QByteArray, int> rows;
    const auto add = [&](const std::string &key, const std::string &display) -> File * {
        if (key.empty() || key.size() > 4096 || key.find('\0') != std::string::npos || display.empty())
            return nullptr;
        auto path = QByteArray::fromStdString(key);
        if (rows.contains(path)) return nullptr;
        rows.insert(path, out.files.size());
        out.files.append({std::move(path), QString::fromStdString(display), tr("无暂存差异"),
                          QStringLiteral("—"), QStringLiteral("—")});
        return &out.files.last();
    };
    for (const auto &entry : tracked.files()) {
        auto *row = add(entry.path_key(), entry.display_path());
        if (!row || !regular(entry.mode()) || !oidValid(entry.oid(), length)) return std::nullopt;
        row->headMode = row->mode = modeText(entry.mode());
        row->headOid = row->oid = QString::fromStdString(entry.oid());
    }
    for (const auto &entry : tracked.exceptions()) {
        auto *row = add(entry.path_key(), entry.display_path());
        if (!row || !exceptionDetails(entry, length, *row)) return std::nullopt;
    }
    for (const auto &entry : tracked.untracked()) {
        auto *row = add(entry.path_key(), entry.display_path());
        if (!row) return std::nullopt;
        row->staged = QStringLiteral("—");
        row->untracked = true;
    }
    QHash<QByteArray, const StagedFile *> changes;
    for (const auto &f : staged.files()) {
        const auto key = QByteArray::fromStdString(f.path_key());
        if (changes.contains(key) || !validChange(f, length)) return std::nullopt;
        changes.insert(key, &f);
        const int i = rows.value(key, -1);
        File *row = i < 0 ? add(f.path_key(), f.display_path()) : &out.files[i];
        if (!row || row->displayPath != QString::fromStdString(f.display_path())) return std::nullopt;
        if (f.kind() == STAGED_DELETED) {
            // D + an untracked replacement is a single path with two states.
            if (i >= 0 && !row->untracked) return std::nullopt;
            row->entry = Entry::Deleted;
            row->category = tr("索引已删除");
            row->note = row->untracked ? tr("已从索引删除，工作树中有同名未跟踪文件。") :
                tracked.untracked_checked() ? tr("已从索引删除，本次未发现同名未跟踪路径。") :
                tr("已从索引删除，未检查工作树是否有同名文件。");
        } else if (i < 0) {
            // Older cores and unsupported keys may only have a staged row.
            if (!out.omitted) return std::nullopt;
            --out.omitted;
            row->entry = Entry::Summary;
            row->conflict = f.kind() == STAGED_UNMERGED;
            row->category = tr("仅暂存摘要");
            row->mode = modeText(f.new_mode());
            if (f.new_mode()) row->oid = QString::fromStdString(f.new_oid());
        } else if (row->untracked || row->conflict != (f.kind() == STAGED_UNMERGED) ||
            (!row->conflict && (row->mode != modeText(f.new_mode()) ||
                row->oid != QString::fromStdString(f.new_oid())))) {
            return std::nullopt;
        }
        row->headMode = modeText(f.old_mode());
        row->headOid = f.old_mode() ? QString::fromStdString(f.old_oid()) : QStringLiteral("—");
        row->staged = stagedLabel(f.kind());
        row->stagedChange = !row->conflict;
        if (f.kind() == STAGED_TYPE_CHANGED && row->ordinary()) {
            row->entry = Entry::Special;
            row->category = tr("仅索引信息");
        }
    }
    for (const auto &link : tracked.renames()) {
        const auto from = QByteArray::fromStdString(link.old_key());
        const auto to = QByteArray::fromStdString(link.new_key());
        const auto *old = changes.value(from);
        const auto *next = changes.value(to);
        if (!old || !next || old->kind() != STAGED_DELETED || next->kind() != STAGED_ADDED ||
            old->old_oid() != next->new_oid() ||
            (old->old_mode() & 0170000) != (next->new_mode() & 0170000)) return std::nullopt;
        auto &a = out.files[rows.value(from)];
        auto &b = out.files[rows.value(to)];
        if (a.renamed || b.renamed) return std::nullopt;
        a.renamed = b.renamed = true;
        a.staged = tr("改名 · 原路径");
        b.staged = tr("改名 · 新路径");
        a.note = tr("改名为 %1\n%2").arg(b.displayPath, a.note).trimmed();
        b.note = tr("原路径 %1\n%2").arg(a.displayPath, b.note).trimmed();
    }
    if (tracked.preview_available() && std::none_of(out.files.cbegin(), out.files.cend(),
        [](const File &file) { return file.ordinary(); })) return std::nullopt;
    std::sort(out.files.begin(), out.files.end(), [](const File &a, const File &b) {
        return a.pathKey < b.pathKey;
    });
    return out;
}
