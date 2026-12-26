//! One cancellable worker for a sheet. Enumerating a directory returns logical
//! and allocated sizes together, avoiding an open for every file on SMB.
use std::{fs, io, mem::{offset_of, size_of}, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}},
    os::windows::{fs::{OpenOptionsExt, MetadataExt}, io::AsRawHandle, ffi::OsStringExt}};
use windows_sys::Win32::Storage::FileSystem::*;

#[derive(Clone, Default)]
pub(super) struct Totals {
    pub files: u64, pub folders: u64, pub bytes: u64, pub disk: u64,
    pub unavailable: u64, pub links: u64, pub missing_disk: u64,
}

#[derive(Default)]
pub(super) struct View {
    pub meta: Option<fs::Metadata>,
    pub totals: Totals,
    pub capacity: Option<(u64, u64)>,
    pub error: String,
    pub finished: bool,
    pub extra: std::collections::HashMap<usize, Vec<(String, String)>>,
}

#[derive(Default)]
pub(super) struct Work {
    pub view: Mutex<View>,
    pub stop: AtomicBool,
}

fn handle(path: &Path, access: u32) -> io::Result<fs::File> {
    fs::OpenOptions::new().read(true).access_mode(access).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).open(path)
}

fn allocation(path: &Path) -> io::Result<u64> {
    let file = handle(path, FILE_READ_ATTRIBUTES)?;
    let mut m = FILE_STANDARD_INFO::default();
    if unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileStandardInfo, (&mut m as *mut FILE_STANDARD_INFO).cast(),
        size_of::<FILE_STANDARD_INFO>() as u32) } == 0 { return Err(io::Error::last_os_error()); }
    u64::try_from(m.AllocationSize).map_err(io::Error::other)
}

fn add(t: &mut Totals, stack: &mut Vec<PathBuf>, path: impl FnOnce() -> PathBuf, attr: u32, size: u64, disk: Option<u64>) {
    if attr & FILE_ATTRIBUTE_REPARSE_POINT != 0 { t.links += 1; return; }
    if attr & FILE_ATTRIBUTE_DIRECTORY != 0 {
        t.folders += 1;
        stack.push(path());
    } else {
        t.files += 1;
        t.bytes = t.bytes.saturating_add(size);
        if let Some(d) = disk { t.disk = t.disk.saturating_add(d); } else { t.missing_disk += 1; }
    }
}

fn directory(path: &Path, buf: &mut [u64], stack: &mut Vec<PathBuf>, totals: &mut Totals, work: &Work) -> io::Result<()> {
    let file = handle(path, FILE_LIST_DIRECTORY)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 { totals.links += 1; return Ok(()); }
    let mut first = true;
    loop {
        if work.stop.load(Relaxed) { return Ok(()); }
        let cap = std::mem::size_of_val(buf);
        let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileFullDirectoryInfo, buf.as_mut_ptr().cast(), cap as u32) };
        if ok == 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(18) { break; }
            if !first { return Err(e); }
            // Older share providers may not implement FileFullDirectoryInfo.
            for entry in fs::read_dir(path)? {
                if work.stop.load(Relaxed) { break; }
                let Ok(entry) = entry else { totals.unavailable += 1; continue };
                let Ok(m) = entry.metadata() else { totals.unavailable += 1; continue };
                add(totals, stack, || entry.path(), m.file_attributes(), m.len(), None);
            }
            break;
        }
        first = false;
        let mut at = 0usize;
        while at + size_of::<FILE_FULL_DIR_INFO>() <= cap {
            let base = unsafe { buf.as_ptr().cast::<u8>().add(at) };
            let row = unsafe { base.cast::<FILE_FULL_DIR_INFO>().read_unaligned() };
            let len = row.FileNameLength as usize;
            let start = offset_of!(FILE_FULL_DIR_INFO, FileName);
            if len & 1 != 0 || len == 0 || len > cap - at - start { return Err(io::ErrorKind::InvalidData.into()); }
            let name = unsafe { std::slice::from_raw_parts(base.add(start).cast::<u16>(), len / 2) };
            if name != [46] && name != [46,46] {
                add(totals, stack, || path.join(std::ffi::OsString::from_wide(name)), row.FileAttributes,
                    row.EndOfFile.max(0) as u64, u64::try_from(row.AllocationSize).ok());
            }
            if row.NextEntryOffset == 0 { break; }
            let step = row.NextEntryOffset as usize;
            if step < start + len || step & 7 != 0 || step > cap - at { return Err(io::ErrorKind::InvalidData.into()); }
            at += step;
        }
        work.publish(totals);
    }
    Ok(())
}

impl Work {
    fn publish(&self, totals: &Totals) {
        if let Ok(mut v) = self.view.try_lock() { v.totals = totals.clone(); }
    }

    fn scan(&self, paths: &[PathBuf]) {
        let mut totals = Totals::default();
        let mut stack = Vec::new();
        for path in paths {
            if self.stop.load(Relaxed) { return; }
            let m = match fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(e) => {
                    if paths.len() == 1 { self.view.lock().unwrap().error = e.to_string(); }
                    totals.unavailable += 1;
                    continue;
                }
            };
            if paths.len() == 1 { self.view.lock().unwrap().meta = Some(m.clone()); }
            if path.parent().is_none() {
                let (mut free, mut total) = (0, 0);
                if unsafe { GetDiskFreeSpaceExW(crate::jobs::long_path(path).as_ptr(), &mut free, &mut total, std::ptr::null_mut()) } != 0 {
                    self.view.lock().unwrap().capacity = Some((total, free));
                } else { self.view.lock().unwrap().error = io::Error::last_os_error().to_string(); }
                continue;
            }
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 { totals.links += 1; continue; }
            if m.is_dir() {
                if paths.len() > 1 { totals.folders += 1; }
                stack.push(path.clone());
            } else { add(&mut totals, &mut stack, || path.clone(), m.file_attributes(), m.len(), allocation(path).ok()); }
        }
        let mut buf = vec![0u64; 8192];
        while let Some(path) = stack.pop() {
            if self.stop.load(Relaxed) { return; }
            if directory(&path, &mut buf, &mut stack, &mut totals, self).is_err() { totals.unavailable += 1; }
            self.publish(&totals);
        }
        let mut v = self.view.lock().unwrap();
        v.totals = totals;
        v.finished = true;
    }

    pub fn start(paths: Vec<PathBuf>) -> Arc<Self> {
        let work = Arc::new(Self::default());
        let worker = work.clone();
        std::thread::spawn(move || worker.scan(&paths));
        work
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_junction_markers_never_descend_into_the_target() {
        let mut totals = Totals::default();
        let mut stack = Vec::new();
        add(&mut totals, &mut stack, || unreachable!(), FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT, 999, None);
        assert!(stack.is_empty() && totals.links == 1 && totals.bytes == 0);
        let w = Work::default();
        w.stop.store(true, Relaxed);
        w.scan(&[PathBuf::from(env!("CARGO_MANIFEST_DIR"))]);
        assert!(!w.view.lock().unwrap().finished);
    }

    #[test]
    fn multiple_scan_batches_do_not_double_count_unicode_files() {
        let dir = std::env::temp_dir().join(format!("Avalon-multi-{:?}", windows::core::GUID::new().unwrap()));
        fs::create_dir(&dir).unwrap();
        for n in 0..790 { fs::write(dir.join(format!("item-資料-{n}.bin")), b"abc").unwrap(); }
        let a = dir.join("item-資料-456.bin");
        let b = dir.join("item-資料-457.bin");
        let many = Work::default();
        many.scan(&[a,b]);
        let all = Work::default();
        all.scan(std::slice::from_ref(&dir));
        let r = &all.view.lock().unwrap().totals;
        assert_eq!((r.files,r.bytes,r.folders,r.unavailable), (790,2370,0,0));
        let totals = &many.view.lock().unwrap().totals;
        assert_eq!((totals.files,totals.bytes), (2,6));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nested_tree_logical_and_allocated_sizes() {
        let root = std::env::temp_dir().join(format!("Avalon-prop-{:?}", windows::core::GUID::new().unwrap()));
        fs::create_dir_all(root.join("資料/empty")).unwrap();
        fs::write(root.join("資料/one.txt"), "payload").unwrap();
        fs::write(root.join("zero"), "").unwrap();
        let work = Work::default();
        work.scan(std::slice::from_ref(&root));
        let v = work.view.lock().unwrap();
        assert!(v.finished && v.totals.unavailable == 0 && v.totals.missing_disk == 0);
        assert_eq!((v.totals.files, v.totals.folders, v.totals.bytes), (2,2,7));
        assert_eq!(v.totals.disk, allocation(&root.join("資料/one.txt")).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
}
