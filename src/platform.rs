use std::{fs, io, path::Path};

#[cfg(unix)]
mod native {
    use super::*;
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
    }

    pub fn entry_info(path: &Path) -> io::Result<((u64, u64), bool)> {
        let meta = fs::symlink_metadata(path)?;
        Ok(((meta.dev(), meta.ino()), meta.is_symlink()))
    }

    pub fn link(target: &Path, dest: &Path, _directory: bool) -> io::Result<()> {
        std::os::unix::fs::symlink(target, dest)
    }

    pub fn executable(meta: &fs::Metadata) -> bool {
        meta.permissions().mode() & 0o111 != 0
    }

    pub fn set_git_mode(file: &fs::File, executable: bool) -> io::Result<()> {
        file.set_permissions(fs::Permissions::from_mode(if executable {
            0o755
        } else {
            0o644
        }))
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::os::windows::{
        ffi::OsStrExt,
        fs::{OpenOptionsExt, symlink_dir, symlink_file},
        io::AsRawHandle,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle, MoveFileExW,
    };

    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        fn wide(path: &Path) -> io::Result<Vec<u16>> {
            let mut buf: Vec<_> = path.as_os_str().encode_wide().collect();
            if buf.contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "NUL in file path",
                ));
            }
            buf.push(0);
            Ok(buf)
        }
        let (from, to) = (wide(from)?, wide(to)?);
        // Both buffers are NUL-terminated. Flags zero excludes replacement and cross-volume copies.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn entry_info(path: &Path) -> io::Result<((u64, u64), bool)> {
        let file = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // The handle stays open for the call. OPEN_REPARSE_POINT identifies a link itself.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok((
            (u64::from(info.dwVolumeSerialNumber), index),
            file.metadata()?.is_symlink(),
        ))
    }

    pub fn link(target: &Path, dest: &Path, directory: bool) -> io::Result<()> {
        let result = if directory {
            symlink_dir(target, dest)
        } else {
            symlink_file(target, dest)
        };
        result.map_err(|e| {
            if e.raw_os_error() == Some(1314) {
                io::Error::new(io::ErrorKind::PermissionDenied, format!("Windows needs permission to create the link at {}. Enable Developer Mode or run with symbolic-link privileges", dest.display()))
            } else {
                e
            }
        })
    }

    // Windows files have no Unix executable bit.
    pub fn executable(_meta: &fs::Metadata) -> bool {
        false
    }
    pub fn set_git_mode(_file: &fs::File, _executable: bool) -> io::Result<()> {
        Ok(())
    }
}

pub use native::*;

pub fn link_to(target: &Path, dest: impl AsRef<Path>) -> io::Result<()> {
    link(target, dest.as_ref(), fs::metadata(target)?.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_preserves_an_occupied_destination() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("source");
        let dest = temp.path().join("occupied");
        fs::write(&source, b"new")?;
        fs::write(&dest, b"old")?;
        assert!(rename_new(&source, &dest).is_err());
        assert_eq!(fs::read(&source)?, b"new");
        assert_eq!(fs::read(&dest)?, b"old");
        Ok(())
    }
}
