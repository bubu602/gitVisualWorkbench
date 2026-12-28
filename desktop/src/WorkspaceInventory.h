#pragma once

#include "TrackedFilesModel.h"
#include "gitdock.pb.h"

// Convert two responses from the same snapshot to one row per raw path.
// The model never reconstructs an action key from a display string.
struct WorkspaceInventory {
    QVector<TrackedFilesModel::File> files;
    int omitted = 0;
    static std::optional<WorkspaceInventory> merge(const gitdock::v1::StagedList &staged,
        const gitdock::v1::TrackedList &tracked, int oidLength);
};
