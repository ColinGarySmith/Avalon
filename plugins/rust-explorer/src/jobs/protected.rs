//! Stage protected writes, including the copy phase of a move. Keep all network access in the caller's logon session.
//! Windows receives local files, never credentials, a command line or a move request.
use super::{Progress, probe_write, resolved::{Choice, Item}, batch::copy_new};
use crate::sh::{self, Outcome};
use std::{fs, io, path::{Path, PathBuf}, sync::{Arc, atomic::Ordering::Relaxed}};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT};
use std::os::windows::fs::MetadataExt;

// The broker reports work units, not byte counts. Keep the second half
// of the progress bar for the protected local write.
impl Progress {
    pub(crate) fn broker_progress(&self, total: u32, done: u32) {
        if total == 0 { return; }
        let half = self.total_bytes.load(Relaxed) / 2;
        let copied = (half as u128 * done.min(total) as u128 / total as u128) as u64;
        self.bytes.fetch_max(half + copied, Relaxed);
    }
}

fn fixed(dir: &Path) -> bool {
    let Some(root) = dir.ancestors().last().filter(|r| r.is_absolute()) else { return false };
    unsafe { GetDriveTypeW(super::volume::long_path(root).as_ptr()) == 3 }
}

pub(crate) fn needs_consent(dir: &Path) -> bool {
    fixed(dir) && probe_write(dir).is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

pub(super) fn locked_target(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    fixed(path) && fs::OpenOptions::new().write(true).access_mode(0x10000 | 2).open(path)
        .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

fn check(dir: &Path, items: &[Item]) -> io::Result<()> {
    if items.is_empty() || !fixed(dir) || !dir.is_dir() { return Err(io::ErrorKind::InvalidInput.into()); }
    let mut seen = std::collections::HashSet::new();
    for i in items {
        let rel = i.dst.strip_prefix(dir).map_err(|_| io::ErrorKind::InvalidInput)?;
        if !i.unchanged() || rel.as_os_str().is_empty() || rel.components().any(|c| {
            !matches!(c, std::path::Component::Normal(_)) || c.as_os_str().to_string_lossy().contains(':')
        }) || !seen.insert(rel.to_string_lossy().to_lowercase()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        i.validate_target()?;
    }
    Ok(())
}

// Copy into a new directory, never a shared predictable name. Remove only files
// from this job. Copy (not move) at commit so destination inheritance applies.
pub(super) struct Stage {
    pub(super) root: PathBuf,
    pairs: Vec<(PathBuf, PathBuf)>,
}

impl Stage {
    pub(super) fn new() -> io::Result<Self> {
        let base = sh::known_dir(&windows::Win32::UI::Shell::FOLDERID_LocalAppData)
            .ok_or(io::ErrorKind::NotFound)?;
        if !fixed(&base) { return Err(io::ErrorKind::InvalidInput.into()); }
        let id = windows::core::GUID::new().map_err(io::Error::other)?;
        let root = base.join(format!("Avalon-{id:?}"));
        fs::create_dir(&root)?;
        Ok(Self { root, pairs: Vec::new() })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Staging can contain empty trees and read-only files. Never follow reparse points.
        if let Ok(m) = fs::symlink_metadata(&self.root) {
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
                let _ = fs::remove_dir_all(&self.root);
            }
        }

    }
}

pub(super) fn transfer(dir: &Path, items: &[Item], p: &Arc<Progress>,
    commit: impl FnOnce(&[(PathBuf, PathBuf)], &Path, Arc<Progress>) -> Outcome) -> io::Result<Outcome> {
    check(dir, items)?;
    let mut stage = Stage::new()?;
    p.total_files.store(items.len() as u64, Relaxed);
    for item in items {
        if item.choice == Choice::Skip || item.folder() { continue; }
        p.total_bytes.fetch_add(fs::metadata(&item.src)?.len().saturating_mul(2), Relaxed);
    }
    for item in items {
        if item.choice == Choice::Skip { continue; }
        if !p.wait() { return Ok(Outcome::Cancelled); }
        p.set_current(&item.src);
        let path = stage.root.join(item.dst.strip_prefix(dir).unwrap());
        fs::create_dir_all(path.parent().unwrap())?;
        // Existing directories are never submitted to the shell as merge targets.
        // The first missing subtree is already complete when the broker sees it.
        if item.choice != Choice::Merge && item.dst.parent().is_some_and(Path::is_dir) {
            stage.pairs.push((path.clone(), item.dst.clone()));
        }
        if item.folder() { fs::create_dir(&path)?; continue; }
        let size = fs::metadata(&item.src)?.len();
        if let Err(e) = copy_new(&item.src, &path, size, p) {
            if p.cancelled() { return Ok(Outcome::Cancelled); }
            return Err(e);
        }
    }
    if !p.wait() { return Ok(Outcome::Cancelled); }
    check(dir, items)?;
    p.set_current(dir);
    let outcome = if stage.pairs.is_empty() && !items.iter().any(|i| i.choice == Choice::Skip) { Outcome::Done } else { commit(&stage.pairs, dir, p.clone()) };
    if outcome == Outcome::Done {
        for item in items {
            if item.choice == Choice::Skip { continue; }
            let temp = stage.root.join(item.dst.strip_prefix(dir).unwrap());
            let dst = &item.dst;
            if item.folder() {
                if !fs::symlink_metadata(dst)?.is_dir() { return Err(io::ErrorKind::InvalidData.into()); }
                continue;
            }
            if !crate::copy_conflicts::regular(&fs::symlink_metadata(dst)?) { return Err(io::ErrorKind::InvalidData.into()); }
            super::verified_move::compare(&mut fs::File::open(temp)?, &mut fs::File::open(dst)?, p)?;
        }
        p.bytes.store(p.total_bytes.load(Relaxed), Relaxed);
        p.files.store(items.len() as u64, Relaxed);
    }
    Ok(outcome)
}

pub(super) fn restore(dir: &Path, items: &[Item], p: &Arc<Progress>,
    receipts: &mut std::collections::HashSet<PathBuf>) -> io::Result<Outcome> {
    transfer(dir, items, p, |pairs, dest, job| sh::commit(pairs, dest, job, items, receipts))
}

pub(super) fn logged(dir: &Path, items: &[Item], p: &Arc<Progress>, log: &mut super::journal::Journal) -> io::Result<Outcome> {
    let mut receipts = std::collections::HashSet::new();
    let outcome = transfer(dir, items, p, |pairs, dest, job| sh::commit(pairs, dest, job, items, &mut receipts));
    // A cancelled shell batch can already have completed several copies.
    let mut failure = None;
    for i in items {
        if i.choice == Choice::Merge { continue; }
        if receipts.contains(&i.dst) || (matches!(outcome, Ok(Outcome::Done)) && i.dst.exists()) {
            if let Err(e) = log.written(i) { failure.get_or_insert(e); }
        }
    }
    if let Some(e) = failure { return Err(e); }
    outcome
}

#[cfg(test)]
pub(super) fn perform(dir: &Path, items: &[Item], p: &Arc<Progress>) -> io::Result<Outcome> {
    transfer(dir, items, p, |pairs, dest, job| sh::commit(pairs, dest, job, items, &mut Default::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exercise(source: &Path) {
        let dir = Stage::new().unwrap();
        let dst = dir.root.join(source.file_name().unwrap());
        let items = [Item::new(source, &dir.root, false).unwrap()];
        let p = Progress::new(String::new());
        let mut scratch = PathBuf::new();
        let no = transfer(&dir.root, &items, &p, |pairs, _, _| {
            assert_eq!(p.total_bytes.load(Relaxed), p.bytes.load(Relaxed) * 2);
            p.broker_progress(4, 2);
            assert_eq!(p.bytes.load(Relaxed), p.total_bytes.load(Relaxed) * 3 / 4);
            scratch = pairs[0].0.clone();
            assert_eq!(fs::read(&scratch).unwrap(), fs::read(source).unwrap());
            assert!(!dst.exists());
            Outcome::Cancelled
        }).unwrap();
        assert_eq!(no, Outcome::Cancelled);
        assert!(!scratch.exists() && !dst.exists() && source.exists());
        let p = Progress::new(String::new());
        let yes = perform(&dir.root, &items, &p).unwrap();
        assert_eq!(yes, Outcome::Done);
        assert_eq!(fs::read(&dst).unwrap(), fs::read(source).unwrap());
        assert_eq!(transfer(&dir.root, &items, &p, |_, _, _| panic!("late collision")).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        fs::remove_file(dst).unwrap();
    }

    #[test]
    fn declined_then_approved_batch_and_late_collision() {
        exercise(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"));
    }

    #[test]
    fn smb_fixture_when_supplied() {
        if let Some(source) = std::env::var_os("AVALON_QA_SMB_SOURCE") { exercise(Path::new(&source)); }
    }
}
