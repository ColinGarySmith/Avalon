//! Copy decisions collected by the receiving pane. Never ask the Shell to confirm a second time.
use super::*;
use std::{fs, io, os::windows::fs::MetadataExt, path::PathBuf, ptr};
use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
use volume::long_path;

#[derive(Clone, Copy, PartialEq)]
struct Stamp(u64, u64, u64, u32);

fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    if m.file_attributes() & 0x400 != 0 || !(m.is_file() || m.is_dir()) { return Err(io::ErrorKind::InvalidInput.into()); }
    Ok(Stamp(m.len(), m.creation_time(), m.last_write_time(), m.file_attributes()))
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Choice { Skip, Both, Replace, Create, Merge, Ask }

pub(crate) struct Item {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub choice: Choice,
    pub admin: bool,
    old: Option<Stamp>,
    source: Stamp,
}

pub(crate) struct Approval(Choice, Option<Stamp>);
impl Approval {
    pub(crate) fn check_removal(&self, target: &Path) -> io::Result<()> {
        if self.0 != Choice::Skip { return Err(io::ErrorKind::InvalidInput.into()); }
        self.validate(target)?;
        if target.is_dir() && fs::read_dir(target)?.next().is_some() { return Err(io::ErrorKind::DirectoryNotEmpty.into()); }
        Ok(())
    }

    pub(crate) fn validate(&self, target: &Path) -> io::Result<()> {
        match (self.0, self.1, stamp(target)) {
            (Choice::Skip, Some(old), Ok(now)) if old == now => Ok(()),
            (Choice::Skip, Some(old), Ok(now)) if old.3 & 16 != 0 && old.1 == now.1 && old.3 == now.3 => Ok(()),
            (Choice::Create, None, Err(e)) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            (Choice::Merge, Some(old), Ok(now)) if old.1 == now.1 && old.3 == now.3 => Ok(()),
            (Choice::Replace, Some(old), Ok(now)) if old == now && now.3 & 16 == 0 => Ok(()),
            _ => Err(io::ErrorKind::AlreadyExists.into()),
        }
    }
}

impl Item {
    pub fn new(src: &Path, dir: &Path, taken: bool) -> Option<Self> {
        let dst = dir.join(src.file_name()?);
        let old = if taken { Some(stamp(&dst).ok()?) } else { None };
        let choice = if taken { Choice::Ask } else { Choice::Create };
        Some(Self { src: src.to_owned(), dst, old, choice, admin: false, source: stamp(src).ok()? })
    }

    pub(super) fn restore(src: &Path, dst: &Path, exists: bool) -> io::Result<Self> {
        let old = if exists { Some(stamp(dst)?) } else { None };
        Ok(Self { src: src.to_owned(), dst: dst.to_owned(), old, admin: false, source: stamp(src)?,
            choice: if exists { Choice::Replace } else { Choice::Create } })
    }

    pub(super) fn removal(path: &Path) -> io::Result<Self> {
        let mut item = Self::restore(path, path, true)?;
        item.choice = Choice::Skip; // reserved for approved history removals, never a skipped input
        Ok(item)
    }

    pub(super) fn unchanged(&self) -> bool { stamp(&self.src).ok() == Some(self.source) }

    pub fn folder(&self) -> bool { self.source.3 & 16 != 0 }
    pub fn compatible(&self) -> bool { self.old.is_some_and(|m| (m.3 ^ self.source.3) & 16 == 0) }
    pub(super) fn clear_target(&mut self) { self.old = None; self.choice = Choice::Create; }

    pub(crate) fn guard(&self) -> Approval { Approval(self.choice, self.old) }
    pub(crate) fn validate_target(&self) -> io::Result<()> { self.guard().validate(&self.dst) }

    pub fn details(&self, incoming: bool) -> String {
        let info = if incoming { self.source } else { self.old.unwrap() };
        format!("{}   {}", crate::listing::size_text(info.0), crate::listing::date_text(info.2))
    }

    pub(super) fn replace(&self, p: &Progress) -> io::Result<()> {
        // Stage on the same volume. Cancellation or a failed transfer leaves the original in place.
        let dir = self.dst.parent().unwrap().join(format!(".avalon-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        fs::create_dir(&dir)?;
        let stage = dir.join("new");
        let result = super::batch::copy_new(&self.src, &stage, self.source.0, p).and_then(|_| {
            if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
            if Some(stamp(&self.dst)?) != self.old { return Err(io::ErrorKind::AlreadyExists.into()); }
            let ok = unsafe { ReplaceFileW(long_path(&self.dst).as_ptr(), long_path(&stage).as_ptr(),
                ptr::null(), 0, ptr::null_mut(), ptr::null_mut()) };
            if ok == 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        });
        if result.is_err() { let _ = fs::remove_file(stage); }
        let _ = fs::remove_dir(dir);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_requires_unchanged_target_and_completed_copy() {
        let dir = std::env::temp_dir().join(format!("avalon-conflict-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let src = dir.join("資料.txt");
        fs::write(&src, "original").unwrap();
        let dst = dir.join("out");
        fs::create_dir(&dst).unwrap();
        let target = dst.join(src.file_name().unwrap());
        fs::write(&target, "old").unwrap();
        let item = Item::new(&src, &dst, true).unwrap();
        let p = Progress::new(String::new());
        fs::write(&target, "edited").unwrap();
        assert!(item.replace(&p).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"edited");
        let item = Item::new(&src, &dst, true).unwrap();
        item.replace(&p).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
