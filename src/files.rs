use crate::platform;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tempfile::{Builder, TempDir};
use walkdir::WalkDir;

pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub(crate) fn entries(
    root: &Path,
    include_git: bool,
) -> impl Iterator<Item = Result<(PathBuf, PathBuf)>> + '_ {
    let directory = root.is_dir();
    WalkDir::new(root)
        .min_depth(usize::from(directory))
        .sort_by_file_name()
        .into_iter()
        .filter_entry(move |e| include_git || e.file_name() != OsStr::new(".git"))
        .map(move |item| {
            let item = item?;
            let rel = if directory {
                item.path().strip_prefix(root)?.to_owned()
            } else {
                PathBuf::from("SKILL.md")
            };
            Ok((item.into_path(), rel))
        })
}

pub fn digest(root: &Path, include_git: bool) -> Result<String> {
    let mut hash = Sha256::new();
    for item in entries(root, include_git) {
        let (path, rel) = item?;
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            continue;
        } // Git does not track empty directories.
        let name = rel.as_os_str().as_encoded_bytes();
        hash.update((name.len() as u64).to_be_bytes());
        hash.update(name);
        if meta.is_symlink() {
            hash.update(b"L");
            let target = fs::read_link(path)?;
            let bytes = target.as_os_str().as_encoded_bytes();
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        } else {
            ensure!(meta.is_file(), "Unsupported file at {}", path.display());
            hash.update([b'F', u8::from(platform::executable(&meta))]);
            hash.update(meta.len().to_be_bytes());
            let mut file = fs::File::open(path)?;
            let mut buf = [0; 16384];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

// A single Markdown installation has the same logical layout as <id>/SKILL.md.
pub fn copy_skill(src: &Path, dst: &Path, local: bool) -> Result<()> {
    let source = src.canonicalize()?;
    let src = source.as_path();
    fs::create_dir(dst)?;
    for item in entries(src, local) {
        let (path, rel) = item?;
        let dest = dst.join(rel);
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            fs::create_dir(&dest)?;
        } else if meta.is_symlink() {
            let target = fs::read_link(&path)?;
            let real = path
                .canonicalize()
                .with_context(|| format!("Could not resolve the link at {}", path.display()))?;
            let directory = real.is_dir();
            let target = if local && target.is_absolute() && real.starts_with(src) {
                let mut rebased = PathBuf::new();
                for _ in path.parent().unwrap().strip_prefix(src)?.components() {
                    rebased.push("..");
                }
                rebased.push(real.strip_prefix(src)?);
                rebased
            } else if target.is_absolute() || !real.starts_with(src) {
                ensure!(
                    local,
                    "Remote skill link points outside its directory at {}",
                    path.display()
                );
                real
            } else {
                target
            };
            platform::link(&target, &dest, directory)?;
        } else {
            ensure!(meta.is_file(), "Unsupported file at {}", path.display());
            fs::copy(&path, &dest)?;
        }
    }
    Ok(())
}

pub fn scratch(parent: &Path) -> Result<TempDir> {
    Ok(Builder::new().prefix(".squ-").tempdir_in(parent)?)
}

// Keep every previous entry on its own filesystem until the metadata commit succeeds.
#[derive(Default)]
pub struct Changes {
    undo: Vec<(PathBuf, PathBuf)>,
    temps: Vec<TempDir>,
}

impl Changes {
    pub fn temp(&mut self, parent: &Path) -> Result<PathBuf> {
        let tmp = scratch(parent)?;
        let path = tmp.path().join("item");
        self.temps.push(tmp);
        Ok(path)
    }
    pub fn rename(&mut self, from: &Path, to: &Path) -> Result<()> {
        platform::rename_new(from, to)
            .with_context(|| format!("{} → {}", from.display(), to.display()))?;
        self.undo.push((to.to_owned(), from.to_owned()));
        Ok(())
    }
    pub fn hide(&mut self, path: &Path) -> Result<PathBuf> {
        let backup = self.temp(path.parent().context("Missing parent directory")?)?;
        self.rename(path, &backup)?;
        Ok(backup)
    }
    pub fn finish(mut self) {
        self.undo.clear();
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for (from, to) in self.undo.iter().rev() {
            if platform::rename_new(from, to).is_err() {
                eprintln!(
                    "Restore the backup at {} to {}",
                    from.display(),
                    to.display()
                );
                for dir in self.temps.drain(..) {
                    let _ = dir.keep();
                }
                break;
            }
        }
    }
}
