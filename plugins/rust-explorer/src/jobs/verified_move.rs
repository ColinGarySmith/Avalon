//! Source cleanup is a separate phase. Never recursively delete a merged
//! directory: a skipped or newly arrived child still belongs to the user.
use super::{Progress, resolved::Item};
use std::{fs::{self, File, OpenOptions}, io::{self, Read}, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};
use windows_sys::Win32::Storage::FileSystem::{SetFileInformationByHandle, FileDispositionInfo, FILE_DISPOSITION_INFO,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_FLAG_SEQUENTIAL_SCAN};

pub(super) fn compare(a: &mut File, b: &mut File, p: &Progress) -> io::Result<()> {
    let mut x = vec![0; 256 * 1024];
    let mut y = vec![0; x.len()];
    loop {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        let n = a.read(&mut x)?;
        if n == 0 {
            if b.read(&mut y[..1])? != 0 { return Err(io::ErrorKind::InvalidData.into()); }
            return Ok(());
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] { return Err(io::ErrorKind::InvalidData.into()); }
    }
}

fn verify(i: &Item, p: &Progress, delete: bool) -> io::Result<()> {
    use windows_sys::Win32::Foundation::GENERIC_READ;
    let mut opts = OpenOptions::new();
    opts.read(true).share_mode(FILE_SHARE_READ).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN);
    let mut dst = opts.open(&i.dst)?;
    let mut src = opts.access_mode(GENERIC_READ | if delete { 0x10000 } else { 0 }).open(&i.src)?;
    if !i.unchanged() || !crate::copy_conflicts::regular(&dst.metadata()?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    compare(&mut src, &mut dst, p)?;
    if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
    if delete {
        // Mark precisely the handle we verified. A rename cannot substitute another file.
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe { SetFileInformationByHandle(src.as_raw_handle(), FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn finish(items: &[Item], p: &Progress, complete: bool, log: &mut super::journal::Journal) -> io::Result<()> {
    for i in items {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        p.set_current(&i.dst);
        if i.folder() {
            if !fs::symlink_metadata(&i.dst)?.is_dir() { return Err(io::ErrorKind::InvalidData.into()); }
        } else { verify(i, p, false)?; }
    }
    for i in items.iter().rev() {
        if !p.wait() { return Err(io::ErrorKind::Interrupted.into()); }
        if i.folder() {
            if let Err(e) = fs::remove_dir(&i.src) {
                if complete || e.kind() != io::ErrorKind::DirectoryNotEmpty { return Err(e); }
                continue;
            }
        } else { verify(i, p, true)?; }
        log.removed(i)?;
    }
    Ok(())
}
