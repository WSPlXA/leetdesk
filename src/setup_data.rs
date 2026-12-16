//! Setup-specific storage. Portable ZIPs and MSIX keep their own defaults.

use anyhow::{Context, Result, ensure};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

const REPARSE_POINT: u32 = 0x400;

pub fn data_dir() -> Result<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is missing")?);
    ensure!(local.is_absolute(), "LOCALAPPDATA must be absolute");
    Ok(local.join("LeetDesk").join("data"))
}

pub fn migrate(source: &Path) -> Result<()> {
    let dest = data_dir()?;
    ensure!(!dest.exists(), "installed data already exists");
    let db = source.join("leetdesk.sqlite3");
    ensure!(db.is_file(), "select the portable data directory");
    for suffix in ["-wal", "-shm", "-journal"] {
        ensure!(
            !source.join(format!("leetdesk.sqlite3{suffix}")).exists(),
            "close the portable app before migrating"
        );
    }
    let parent = dest
        .parent()
        .context("cannot locate data directory parent")?;
    fs::create_dir_all(parent)?;
    let source = source.canonicalize()?;
    let parent = parent.canonicalize()?;
    ensure!(
        !parent.starts_with(&source),
        "source must not contain the installed data directory"
    );
    let staged = tempfile::Builder::new()
        .prefix(".migration-")
        .tempdir_in(parent)?;
    copy_tree(&source, staged.path())?;
    // Windows rename normally permits replacing files. MoveFileW does not:
    // if another instance initialized the destination, keep its data intact.
    use std::os::windows::ffi::OsStrExt;
    let wide = |path: &Path| {
        let path: Vec<_> = path.as_os_str().encode_wide().collect();
        ensure!(!path.contains(&0), "NUL in data path");
        Ok::<_, anyhow::Error>(path.into_iter().chain([0]).collect::<Vec<_>>())
    };
    let from = wide(staged.path())?;
    let to = wide(&dest)?;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error()).context("cannot install migrated data");
    }
    Ok(())
}

fn copy_tree(source: &Path, dest: &Path) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let origin = entry.path();
        let target = dest.join(entry.file_name());
        let meta = fs::symlink_metadata(&origin)?;
        ensure!(
            meta.file_attributes() & REPARSE_POINT == 0,
            "cannot migrate a linked file or directory: {}",
            origin.display()
        );
        if meta.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&origin, &target)?;
        } else {
            ensure!(meta.is_file(), "unsupported entry: {}", origin.display());
            fs::copy(&origin, &target)?;
        }
    }
    Ok(())
}
