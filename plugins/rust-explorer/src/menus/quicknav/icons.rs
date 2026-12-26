//! Only visible files with individual icons need a shell lookup. Dropping a
//! branch releases its slots, so a late reply cannot overwrite a new row.
use super::*;
use std::sync::{OnceLock, Weak, atomic::{AtomicI32, Ordering}};

pub(super) const DONE: u32 = WM_APP + 0x684;
pub(super) type Icon = OnceLock<Arc<AtomicI32>>;
type Request = (PathBuf, Weak<AtomicI32>);

#[derive(Default)]
pub(super) struct Files(OnceLock<Option<mpsc::Sender<Request>>>);

impl Files {
    pub fn index(&self, w: HWND, dir: &Path, item: &Entry, name: &str) -> i32 {
        let slot = item.icon.get_or_init(|| {
            let slot = Arc::new(AtomicI32::new(crate::rowicons::type_icon(name,false)));
            let ext = Path::new(name).extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if crate::navigate::own_icon_type(&ext) {
                if let Some(tx) = self.0.get_or_init(|| worker(w as usize)) {
                    let _ = tx.send((dir.join(&item.name), Arc::downgrade(&slot)));
                }
            }
            slot
        });
        slot.load(Ordering::Relaxed)
    }
}

fn worker(window: usize) -> Option<mpsc::Sender<Request>> {
    let (tx,rx) = mpsc::channel::<Request>();
    std::thread::Builder::new().name("Quick Nav icons".into()).spawn(move || unsafe {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        for (path, target) in rx {
            if target.strong_count()==0 { continue; }
            let index = crate::navigate::icon_of(&path,false);
            if let Some(slot) = target.upgrade() {
                slot.store(index,Ordering::Relaxed);
                PostMessageW(window as HWND,DONE,0,0);
            }
        }
        if initialized { CoUninitialize(); }
    }).ok()?;
    Some(tx)
}
