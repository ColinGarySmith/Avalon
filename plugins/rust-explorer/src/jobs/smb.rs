//! Same-session recovery for an ordinary local file copied to an SMB directory.
//! Keep the source locked against writes and replacement. A destination's
//! reported length is not proof of data: SMB may allocate the whole file early.
use super::{Progress, volume::long_path};
use std::{
    mem::size_of,
    fs::{File, FileTimes, OpenOptions},
    io::{self, Read, Seek, Write},
    os::windows::{fs::{MetadataExt, OpenOptionsExt, FileTimesExt}, io::AsRawHandle},
    path::{Component, Path, Prefix},
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::*};

fn remote(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                let root = [letter as u16, 58, 92, 0];
                unsafe { GetDriveTypeW(root.as_ptr()) == 4 }
            }
            _ => false,
        },
        _ => false,
    }
}

// Decline alternate streams (including Zone.Identifier) rather than dropping
// one. Any doubt about stream enumeration also goes to the native copier.
fn ordinary(path: &Path) -> bool {
    unsafe {
        let mut data = WIN32_FIND_STREAM_DATA::default();
        let h = FindFirstStreamW(long_path(path).as_ptr(), FindStreamInfoStandard, &mut data as *mut _ as _, 0);
        if h == INVALID_HANDLE_VALUE { return false; }
        let unnamed = data.cStreamName.starts_with(&[58, 58, 36, 68, 65, 84, 65, 0]);
        let more = FindNextStreamW(h, &mut data as *mut _ as _);
        let end = io::Error::last_os_error().raw_os_error() == Some(38);
        FindClose(h);
        unnamed && more == 0 && end
    }
}

fn identity(f: &File) -> io::Result<(u32,u64)> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0 || info.nNumberOfLinks > 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow)))
}

fn discard(part: &Path, expected: (u32, u64)) {
    if expected.1 == 0 { return; }
    let Ok(file) = OpenOptions::new().read(true).access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(part) else { return };
    if identity(&file).ok() != Some(expected) { return; }
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    unsafe {
        SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo, &info as *const _ as _, size_of::<FILE_DISPOSITION_INFO>() as u32);
    }
}

fn transient(e: &io::Error) -> bool {
    // Stale handles, bad network names and lost transports. Never retry
    // collisions, permissions, quota errors or a failed data comparison.
    matches!(e.raw_os_error(), Some(6 | 53 | 54 | 55 | 58 | 59 | 64 | 67 | 121 | 995 | 1203 | 1222 | 1225 | 1229 | 1231 | 1232 | 1236 | 1460 | 2250))
        || matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::NotConnected | io::ErrorKind::TimedOut | io::ErrorKind::BrokenPipe)
}

fn checkpoint(p: &Progress) -> io::Result<()> {
    if p.wait() { Ok(()) } else { Err(io::ErrorKind::Interrupted.into()) }
}

fn check_prefix(src: &mut File, dst: &mut File, mut n: u64, buf: &mut [u8], p: &Progress) -> io::Result<()> {
    src.rewind()?;
    dst.rewind()?;
    let mut other = vec![0u8; buf.len()];
    while n > 0 {
        checkpoint(p)?;
        let k = n.min(buf.len() as u64) as usize;
        src.read_exact(&mut buf[..k])?;
        dst.read_exact(&mut other[..k])?;
        if buf[..k] != other[..k] { return Err(io::ErrorKind::InvalidData.into()); }
        n -= k as u64;
    }
    Ok(())
}

fn transfer_file(mut src: File, dst: &Path, size: u64, p: &Progress) -> io::Result<()> {
    let meta = src.metadata()?;
    if meta.len() != size { return Err(io::ErrorKind::InvalidData.into()); }
    let times = FileTimes::new().set_created(meta.created()?).set_modified(meta.modified()?);
    let nonce = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let part = dst.with_file_name(format!(".avalon-{}-{nonce:x}.part", std::process::id()));
    let mut buf = vec![0u8; 1024 * 1024];
    let mut confirmed = 0u64;
    let mut original = None;
    let mut deadline = None;
    let mut delay = 1;
    let mut attempt = |deadline: &mut Option<Instant>, delay: &mut u64| -> io::Result<()> {
        checkpoint(p)?;
        let mut out = OpenOptions::new().read(true).write(true).share_mode(0)
            .attributes(meta.file_attributes()).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).create_new(original.is_none()).open(&part)?;
        let id = identity(&out)?;
        if let Some(expected) = original {
            if id != expected || id.1 == 0 { return Err(io::ErrorKind::InvalidData.into()); }
            let have = out.metadata()?.len();
            if have > size { return Err(io::ErrorKind::InvalidData.into()); }
            // A failed write may have reached the server before its reply was lost.
            // Check every byte we skip. Discard only an unacknowledged tail.
            let offset = confirmed.min(have);
            check_prefix(&mut src, &mut out, offset, &mut buf, p)?;
            if have != offset { out.set_len(offset)?; }
            confirmed = offset;
            p.bytes.store(offset, Relaxed);
        } else {
            original = Some(id);
        }
        p.reconnecting.store(false, Relaxed);
        while confirmed < size {
            checkpoint(p)?;
            let n = (size - confirmed).min(buf.len() as u64) as usize;
            src.read_exact(&mut buf[..n])?;
            out.write_all(&buf[..n])?;
            // Bound outstanding redirector cache writes. Otherwise the client can
            // report 100% after a broken connection until the final flush.
            if (confirmed + n as u64) / (16 << 20) != confirmed / (16 << 20) {
                out.sync_data()?;
            }
            confirmed += n as u64;
            p.bytes.store(confirmed, Relaxed);
            *deadline = None;
            *delay = 1;
        }
        checkpoint(p)?;
        out.sync_all()?;
        out.set_times(times)?;
        drop(out);
        // MoveFileW fails if someone has taken the final name in the meantime.
        if unsafe { MoveFileW(long_path(&part).as_ptr(), long_path(dst).as_ptr()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    let result = loop {
        match attempt(&mut deadline, &mut delay) {
            Err(e) if transient(&e) && !p.cancelled() => {
                let end = *deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(300));
                if Instant::now() >= end { break Err(e); }
                p.reconnecting.store(true, Relaxed);
                for _ in 0..delay * 10 {
                    if p.cancelled() { break; }
                    std::thread::sleep(Duration::from_millis(100));
                }
                delay = (delay * 2).min(8);
            }
            result => break result,
        }
    };
    p.reconnecting.store(false, Relaxed);
    if result.is_err() {
        p.bytes.store(0, Relaxed);
        // Only remove the exact file this job created. Set disposition on
        // the verified handle, so a path swap cannot delete a replacement.
        if let Some(expected) = original {
            discard(&part, expected);
        }
    }
    result
}

pub(super) fn transfer(src: &Path, dst: &Path, size: u64, p: &Progress) -> Option<io::Result<()>> {
    if size < 8 * 1024 * 1024 || !remote(dst) || remote(src) { return None; }
    let input = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(src).ok()?;
    let attrs = src.symlink_metadata().ok()?.file_attributes();
    if attrs & !(FILE_ATTRIBUTE_NORMAL | FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED) != 0 || !ordinary(src) { return None; }
    p.set_current(src);
    Some(transfer_file(input, dst, size, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transport_errors_are_retryable() {
        for code in [6, 53, 64, 67, 121, 1231] { assert!(transient(&io::Error::from_raw_os_error(code))); }
        for code in [5, 32, 80, 112, 183] { assert!(!transient(&io::Error::from_raw_os_error(code))); }
        assert!(!transient(&io::ErrorKind::InvalidData.into()));
    }

    #[test]
    fn resume_verifies_the_partial_and_keeps_both_cursors_at_the_offset() {
        let folder = std::env::temp_dir().join(format!("avalon-prefix-{}-{:?}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&folder).unwrap();
        let a = folder.join("source");
        let b = folder.join("partial");
        std::fs::write(&a, b"abcdefgh").unwrap();
        std::fs::write(&b, b"abcdef00").unwrap();
        let mut input = File::open(&a).unwrap();
        let mut output = OpenOptions::new().read(true).write(true).open(&b).unwrap();
        let p = Progress::new(String::new());
        let mut buf = [0; 4];
        check_prefix(&mut input, &mut output, 6, &mut buf, &p).unwrap();
        assert_eq!(input.stream_position().unwrap(), 6);
        assert_eq!(output.stream_position().unwrap(), 6);
        assert_eq!(check_prefix(&mut input, &mut output, 7, &mut buf, &p).unwrap_err().kind(), io::ErrorKind::InvalidData);
        p.cancel.store(true, Relaxed);
        assert_eq!(check_prefix(&mut input, &mut output, 6, &mut buf, &p).unwrap_err().kind(), io::ErrorKind::Interrupted);
        drop((input, output));
        std::fs::remove_file(a).unwrap();
        std::fs::remove_file(b).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
}
