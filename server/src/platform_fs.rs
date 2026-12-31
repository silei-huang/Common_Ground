//! Filesystem operations with platform-specific persistence semantics.
use std::{io, path::Path};

/// Replace a same-directory destination after the caller flushes the temporary
/// file. Errors must propagate to the caller, including after replacement.
#[cfg(not(windows))]
pub(crate) fn replace_synced(temp: &Path, destination: &Path) -> io::Result<()> {
    std::fs::rename(temp, destination)?;
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::File::open(parent)?.sync_all()
}

/// Windows does not expose Unix-style directory fsync through `std::fs::File`.
/// Request write-through on the same-directory replacement and propagate any
/// error; this does not promise Unix-equivalent power-loss guarantees.
#[cfg(windows)]
pub(crate) fn replace_synced(temp: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let mut value: Vec<u16> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"));
        }
        value.push(0);
        Ok(value)
    }
    let from = wide(temp)?;
    let to = wide(destination)?;
    // SAFETY: Both buffers are NUL-terminated and stay alive for the call.
    let ok = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::replace_synced;
    use std::{fs, io::Write, path::PathBuf};

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("cg-w1 持久化 {:016x}", rand::random::<u64>()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn replaces_existing_file_in_unicode_directory() {
        let dir = TestDirectory::new();
        let temp = dir.0.join("temporary file");
        let destination = dir.0.join("ledger.json");
        fs::write(&destination, b"old").unwrap();
        let mut file = fs::File::create(&temp).unwrap();
        file.write_all(b"new").unwrap();
        file.sync_all().unwrap();
        drop(file);
        replace_synced(&temp, &destination).unwrap();
        assert_eq!(fs::read(destination).unwrap(), b"new");
        assert!(!temp.exists());
    }

    #[test]
    fn replacement_failure_preserves_existing_data_and_reports_error() {
        let dir = TestDirectory::new();
        let temp = dir.0.join("temporary file");
        let destination = dir.0.join("ledger.json");
        fs::write(&temp, b"new").unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("sentinel"), b"old").unwrap();
        assert!(replace_synced(&temp, &destination).is_err());
        assert_eq!(fs::read(&temp).unwrap(), b"new");
        assert_eq!(fs::read(destination.join("sentinel")).unwrap(), b"old");
    }
}
