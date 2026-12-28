//! Owned, disposable test repositories. No caller-supplied root paths.
#[cfg(not(windows))]
pub use tempfile::TempDir;

#[cfg(windows)]
pub use windows::TempDir;

#[cfg(windows)]
mod windows {
    use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
    use cap_std::{ambient_authority, fs::{Dir, OpenOptions, OpenOptionsExt}};
    use std::{io, os::windows::fs::MetadataExt as WinMetadataExt, path::Path};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, SYNCHRONIZE,
    };

    pub struct TempDir {
        // Drop the directory handle before tempfile removes its own tree.
        root: Dir,
        temp: tempfile::TempDir,
    }

    impl TempDir {
        pub fn new() -> io::Result<Self> {
            let temp = tempfile::tempdir()?;
            let root = Dir::open_ambient_dir(temp.path(), ambient_authority())?;
            Ok(Self { root, temp })
        }

        pub fn path(&self) -> &Path { self.temp.path() }
    }

    // Git for Windows leaves read-only loose objects and pack files. Only
    // touch regular single-link files in our own .git/objects subtree, by
    // exclusive handle. Refuse reparse points and directory substitutions.
    fn prepare_objects(dir: &Dir, depth: u8, git_dir: bool, objects: bool) -> io::Result<()> {
        if depth > 12 { return Ok(()); }
        let device = dir.dir_metadata()?.dev();
        for item in dir.entries()? {
            let name = item?.file_name();
            let seen = dir.symlink_metadata(&name)?;
            if seen.is_symlink() || seen.dev() != device { continue; }
            if seen.is_dir() {
                let child = dir.open_dir_nofollow(&name)?;
                let actual = child.dir_metadata()?;
                if actual.dev() != device || actual.ino() != seen.ino() ||
                    child.try_clone()?.into_std_file().metadata()?.file_attributes() &
                        FILE_ATTRIBUTE_REPARSE_POINT != 0 { continue; }
                prepare_objects(&child, depth + 1, name == ".git", objects || (git_dir && name == "objects"))?;
            } else if objects && seen.is_file() && seen.permissions().readonly() && seen.nlink() == 1 {
                let mut opts = OpenOptions::new();
                opts.read(true).follow(FollowSymlinks::No).share_mode(0)
                    .access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES | SYNCHRONIZE);
                let file = dir.open_with(&name, &opts)?;
                let actual = file.metadata()?;
                let file = file.into_std();
                let metadata = file.metadata()?;
                if !actual.is_file() || actual.dev() != device || actual.ino() != seen.ino() ||
                    actual.nlink() != 1 || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    continue;
                }
                let mut permissions = metadata.permissions();
                permissions.set_readonly(false);
                file.set_permissions(permissions)?;
            }
        }
        Ok(())
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            // No deletion fallback on an unverified path. tempfile owns cleanup.
            let _ = prepare_objects(&self.root, 0, false, false);
        }
    }
}
