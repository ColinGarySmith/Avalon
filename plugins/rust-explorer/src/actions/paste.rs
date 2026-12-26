use crate::*;
use super::warn;

pub(crate) const RESORT_TIMER: usize = 13;

fn clipboard_sequence() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

fn clear_cut(completed: bool, original: u32, current: u32) -> bool {
    completed && original != 0 && original == current
}

/// Pastes that arrived while a job was running: one job at a time (see `paste`).
struct Queued { paths: Vec<PathBuf>, dir: PathBuf, cut: Option<u32> }

thread_local! {
    static QUEUED: RefCell<Vec<Queued>> = const { RefCell::new(Vec::new()) };
    static CUT_PENDING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Our own copier can take `paths` into `dir` directly: no name clash other than the items themselves, and writable.
fn direct_copy(paths: &[PathBuf], dir: &PathBuf, cut: bool) -> bool {
    !(cut && paths.iter().all(|p| jobs::same_volume(p, dir))) && jobs::can_fast_copy(paths, dir) && !jobs::clashes(paths, dir) && jobs::writable(dir)
}

/// Pastes what is on the system clipboard (files copied or cut here or in any other file manager).
/// Copies and moves to another drive run in our own copier (jobs.rs: parallel on SSDs, unbuffered for big files); moves on the
/// same drive, merges and protected writes are reviewed by Avalon. Virtual providers keep their own path.
pub(crate) fn paste(h: HWND, dir: &PathBuf) {
    if zipx::split_zip(dir).is_some() { return; } // an archive is read-only here
    let clipboard = clipboard_sequence();
    // this cut is already on its way (the clipboard keeps it until it has arrived)
    if clipboard != 0 && CUT_PENDING.get() == clipboard && (copy_conflicts::pending() || jobs::busy() || QUEUED.with_borrow(|q| !q.is_empty())) { return; }
    // shortcut: "cut" on a phone pastes as a copy, the originals stay
    let Some((paths, cut)) = sh::clip_get() else {
        match sh::paste_items(h, dir) {
            sh::Outcome::Done => record_unsupported(), // shell items / virtual files: no paths to undo
            sh::Outcome::Cancelled => {}
            sh::Outcome::Failed(e) => warn(h, &e),
        }
        return;
    };
    // A cut stays on the clipboard until the job reports the original sequence.
    let seq = cut.then_some(clipboard);
    if !desk() && !dir.starts_with(sh::PORTABLE) && cut && dir.is_absolute() && !h.is_null() {
        if request(h, &paths, dir, clipboard) { CUT_PENDING.set(clipboard); }
    } else if direct_copy(&paths, dir, cut) {
        if start_copy(h, paths, dir, seq) { CUT_PENDING.set(seq.unwrap_or(0)); }
    } else if shell_paste(h, cut, &paths, dir) && clear_cut(cut, clipboard, clipboard_sequence()) {
        sh::clip_clear();
    }
}

fn request(h: HWND, paths: &[PathBuf], dir: &Path, seq: u32) -> bool {
    if jobs::busy() || copy_conflicts::pending() { return queue_copy(paths, dir, Some(seq)); }
    jobs::batch::plan(h as isize, paths, dir, Some(seq))
}

pub(crate) fn queue_copy(paths: &[PathBuf], dir: &Path, cut: Option<u32>) -> bool {
    QUEUED.with_borrow_mut(|q| q.push(Queued { paths: paths.to_vec(), dir: dir.to_owned(), cut }));
    true
}

fn start_copy(h: HWND, paths: Vec<PathBuf>, dir: &Path, cut: Option<u32>) -> bool {
    if !jobs::busy() && !copy_conflicts::pending() { return jobs::copy(h as isize, paths, dir.to_owned(), cut); }
    QUEUED.with_borrow_mut(|q| q.push(Queued { paths, dir: dir.to_owned(), cut }));
    true
}

/// Filesystem drops share the paste worker, including UNC paths and mapped drives.
/// A move must finish before OLE reports MOVE to the source.
pub(crate) fn drop_paths(h: HWND, copy: bool, paths: Vec<PathBuf>, dir: &PathBuf) -> bool {
    if copy && !desk() && !dir.starts_with(sh::PORTABLE) && direct_copy(&paths, dir, false) {
        return start_copy(h, paths, dir, None);
    }
    shell_paste(h, !copy, &paths, dir)
}

/// "Paste shortcut", as in Explorer: a `.lnk` in `dir` for each file or folder on the clipboard ("name - Shortcut",
/// numbered when taken). The clipboard keeps what it holds, also after a cut. Returns the shortcuts made.
pub(crate) fn paste_shortcuts(h: HWND, dir: &PathBuf) -> Vec<PathBuf> {
    if zipx::split_zip(dir).is_some() { return Vec::new(); } // an archive is read-only here
    let Some((paths, _)) = sh::clip_get() else { return Vec::new() };
    let mut made = Vec::new();
    for p in &paths {
        match sh::create_shortcut(p, dir) {
            Ok(lnk) => made.push(lnk),
            Err(e) => {
                warn(h, &e); // one box, not one per item: the rest would fail the same way (a read-only folder)
                break;
            }
        }
    }
    made
}

pub(crate) fn paste_shortcut_label() -> &'static str {
    t!("Вставить ярлык", "Paste shortcut", ja: "ショートカットの貼り付け", pt: "Colar atalho", zh: "粘贴快捷方式", cs: "Vložit zástupce", es: "Pegar acceso directo", de: "Verknüpfung einfügen", fr: "Coller le raccourci", tr: "Kısayol yapıştır", tw: "貼上捷徑", ko: "바로 가기 붙여넣기", uk: "Вставити ярлик")
}

/// A job moved everything that was cut: the clipboard is emptied, unless something else was copied meanwhile.
pub(crate) fn cut_arrived(clipboard: u32) {
    if clear_cut(true, clipboard, clipboard_sequence()) { sh::clip_clear(); }
}

/// Starts pastes held while another job was running (see `paste`); called when a job finishes.
pub(crate) fn drain_queued(h: HWND) {
    if jobs::busy() || copy_conflicts::pending() { return; }
    while let Some(Queued { paths, dir, cut }) = QUEUED.with_borrow_mut(|q| (!q.is_empty()).then(|| q.remove(0))) {
        // The disk may have changed while it waited (a name appeared, a source went away): judge it again as a fresh paste.
        if let Some(seq) = cut.filter(|_| !desk() && dir.is_absolute() && !dir.starts_with(sh::PORTABLE)) {
            if request(h, &paths, &dir, seq) { return; }
        } else if direct_copy(&paths, &dir, cut.is_some()) {
            if jobs::copy(h as isize, paths, dir, cut) { return; }
        } else {
            if shell_paste(h, cut.is_some(), &paths, &dir) {
                if let Some(seq) = cut { cut_arrived(seq); }
            }
            if jobs::busy() || copy_conflicts::pending() { return; }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filesystem_drop_uses_paste_worker_until_a_conflict() {
        let dir = std::env::temp_dir().join(format!("avalon-drop-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let paths = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")];
        assert!(direct_copy(&paths, &dir, false));
        std::fs::write(dir.join("Cargo.toml"), "existing").unwrap();
        assert!(!direct_copy(&paths, &dir, false));
        std::fs::remove_file(dir.join("Cargo.toml")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }


    #[test]
    fn cancelled_or_superseded_cut_stays_on_clipboard() {
        assert!(clear_cut(true, 10, 10));
        assert!(!clear_cut(false, 10, 10));
        assert!(!clear_cut(true, 10, 11));
        assert!(!clear_cut(true, 0, 0));
    }
}

