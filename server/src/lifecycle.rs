//! Unix half of the cross-process data-directory lifecycle gate.
use fs2::FileExt;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

fn gate_for(root: &Path) -> io::Result<File> {
    let parent = root
        .parent()
        .ok_or_else(|| invalid("lifecycle root has no parent"))?;
    let parent = fs::canonicalize(parent)?;
    let uid = unsafe { libc::geteuid() };
    for ancestor in parent.ancestors() {
        let info = fs::symlink_metadata(ancestor)?;
        if !info.is_dir()
            || (info.uid() != 0 && info.uid() != uid)
            || (info.mode() & 0o022 != 0 && info.mode() & libc::S_ISVTX as u32 == 0)
        {
            return Err(invalid("untrusted lifecycle parent"));
        }
    }
    let directory = parent.join(".cg-lifecycle");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(&directory)?;
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(invalid("unsafe lifecycle directory"));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(directory.join("gate.lock"))?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(invalid("unsafe lifecycle lock"));
    }
    FileExt::try_lock_shared(&file)?;
    Ok(file)
}

pub(crate) fn shared_for_ledger(path: &Path) -> io::Result<Vec<File>> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = fs::canonicalize(parent)?;
    let mut roots: Vec<PathBuf> = vec![root.clone()];
    if root.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "server" | "controller" | "web"
        )
    }) {
        if let Some(parent) = root.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    roots.sort();
    roots.dedup();
    roots.iter().map(|root| gate_for(root)).collect()
}
