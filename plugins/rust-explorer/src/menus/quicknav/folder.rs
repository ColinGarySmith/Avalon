//! Read once per selected folder. Discard a late result as soon as its branch has been replaced.
use super::*;
use std::{sync::atomic::Ordering, os::windows::fs::MetadataExt};

pub(super) struct Read {
    pub rx: mpsc::Receiver<Body>,
    stop: Arc<AtomicBool>,
}

impl Drop for Read {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

fn collect(path: &Path, hidden: bool, stop: &AtomicBool) -> std::io::Result<Vec<Entry>> {
    let mut items = Vec::new();
    if let Some((archive,inner)) = zipx::split_zip(path) {
        let rows = zipx::list_dir(&archive,&inner).map_err(std::io::Error::other)?;
        for row in rows {
            if stop.load(Ordering::Relaxed) { return Ok(Vec::new()); }
            if row.name.is_empty() || row.name.contains(['/', '\\', ':']) || matches!(row.name.as_str(),"."|"..") { continue; }
            items.push(Entry { name:row.name.into(), folder:row.dir, icon:Default::default() });
        }
    } else {
        for entry in std::fs::read_dir(path)? {
            if stop.load(Ordering::Relaxed) { return Ok(Vec::new()); }
            let entry = entry?;
            // On Windows DirEntry::metadata uses the enumeration record. Never stat a row while painting.
            let flags = entry.metadata()?.file_attributes();
            if !hidden && flags & 2 != 0 { continue; }
            items.push(Entry { name: entry.file_name(), folder: flags & 16 != 0, icon: Default::default() });
        }
    }
    items.sort_by_cached_key(|entry| (!entry.folder,crate::listing::name_key(&entry.name.to_string_lossy())));
    Ok(items)
}

pub(super) fn scan(window: usize, path: PathBuf) -> std::io::Result<Read> {
    let (tx,rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let hidden = SHOW_HIDDEN.load(Ordering::Relaxed);
    std::thread::Builder::new().name("Quick Nav".into()).spawn(move || {
        let result = match collect(&path,hidden,&flag) {
            Ok(entries) => Body::Folder(entries),
            Err(e) => Body::Notice(e.to_string()),
        };
        if !flag.load(Ordering::Relaxed) && tx.send(result).is_ok() {
            unsafe { PostMessageW(window as HWND, READY, 0, 0); }
        }
    })?;
    Ok(Read { rx,stop })
}

// Keep the old rows visible while SMB enumeration runs. The receiver belongs
// to the column, so navigating away drops its result with the old branch.
pub(super) fn apply_updates(nav: &mut Nav, bounds: RECT) {
    let page = nav.page(bounds);
    for (index,col) in nav.cols.iter_mut().enumerate() {
        let Some(read) = &col.reload else { continue };
        let Ok(body) = read.rx.try_recv() else { continue };
        col.reload = None;
        let Body::Folder(rows) = body else { continue };
        if col.reload_rows(rows,page) {
            if nav.hot.is_some_and(|hit| hit.0 == index) { nav.hot = None; }
            if nav.down.is_some_and(|hit| hit.0 == index) { nav.down = None; }
        }
    }
}

impl Column {
    fn reload_rows(&mut self, rows: Vec<Entry>, page: usize) -> bool {
        let Body::Folder(old) = &self.body else { return false };
        let remap = |i: usize| {
            let entry = old.get(i)?;
            rows.iter().position(|e| e.name == entry.name)
        };
        self.selected = self.selected.and_then(remap);
        self.top = remap(self.top).unwrap_or(self.top).min(rows.len().saturating_sub(page));
        self.body = Body::Folder(rows);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_refresh_keeps_visible_and_selected_names() {
        let entries = |names: &[&str]| names.iter().map(|name| Entry {
            name: (*name).into(), folder: false, icon: Default::default(),
        }).collect::<Vec<_>>();
        let mut col = Column { path: PathBuf::new(), reload: None, selected: None, top: 0, body: Body::Folder(vec![]) };
        assert!(col.reload_rows(entries(&["b","c","d","e"]),2));
        assert_eq!(col.count(),4);
        col.top = 1;
        col.selected = Some(2);
        assert!(col.reload_rows(entries(&["a","b","c","d","e"]),2));
        assert_eq!((col.top,col.selected),(2,Some(3)));
    }

    #[test]
    fn numeric_seasons_in_zip_columns() {
        let root=std::env::temp_dir().join(format!("avalon-sort-{}.zip",std::process::id()));
        let f=std::fs::OpenOptions::new().write(true).create_new(true).open(&root).unwrap();
        let mut zip=zipx::Writer::new(f);
        for n in [10,1,11,2] { zip.add_dir(&format!("Series/Season {n}/"),(0,0)).unwrap(); }
        drop(zip.finish().unwrap());
        let result=collect(&root.join("Series"),true,&AtomicBool::new(false));
        std::fs::remove_file(&root).unwrap();
        let names=result.unwrap().into_iter().map(|row|row.name).collect::<Vec<_>>();
        assert_eq!(names,["Season 1","Season 2","Season 10","Season 11"]);
    }

    #[test]
    fn listing_is_shallow_and_cancellable() {
        let root = std::env::temp_dir().join(format!("avalon-nav-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        let dir = root.join("資料");
        let file = root.join("a.txt");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(&file,b"A").unwrap();
        let items = collect(&root,true,&AtomicBool::new(false)).unwrap();
        assert_eq!(items.len(),2);
        assert!(items[0].folder && items[0].name=="資料");
        assert_eq!(items[1].name,"a.txt");
        assert!(collect(&root,true,&AtomicBool::new(true)).unwrap().is_empty());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
