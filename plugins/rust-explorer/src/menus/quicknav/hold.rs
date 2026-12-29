//! A stationary primary-button press opens a real folder in Details.
// The list view can run its own drag loop, so also check elapsed time at NM_CLICK.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use std::time::{Duration,Instant};

thread_local! {
    // A hold is temporary. Explicit Details remains a separate choice.
    static TEMPORARY: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
    static LEAVING: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    static ON: Cell<bool> = const { Cell::new(false) };
}
pub(crate) fn init() { ON.set(!desk() && cfg!(feature="shell-preview")); }
pub(crate) fn enabled() -> bool { ON.get() && !recycle::visible() }
pub(crate) fn temporary(list: HWND) -> bool { !list.is_null() && TEMPORARY.get() == list }

pub(crate) fn set(h: HWND, on: bool) {
    // The Bin has its own Details list. Keep the underlying folder mode for when it closes.
    if recycle::visible() { return; }
    TEMPORARY.set(std::ptr::null_mut());
    let list = ST.with_borrow(|s| s.list);
    if !list.is_null() { unsafe { dismiss(list); } }
    ON.set(on);
    set_thumbs(h,false);
    if !list.is_null() { unsafe { ui::measure_columns(list,true); } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style { Quick, Held, Details }

pub(crate) fn style() -> Style {
    if recycle::visible() { Style::Details }
    else if enabled() { Style::Quick }
    else if temporary(ST.with_borrow(|s| s.list)) { Style::Held }
    else { Style::Details }
}

pub(crate) fn restore(h: HWND, style: Style) {
    if recycle::visible() || self::style() == style { return; }
    set(h,style == Style::Quick);
    if style == Style::Held { TEMPORARY.set(ST.with_borrow(|s| s.list)); }
}

pub(crate) enum ReturnView {
    PreviousFolder,
    SameFolder(PathBuf),
}

pub(crate) fn toggle_folder_details(h: HWND) {
    if enabled() {
        let dir = cur_dir();
        let folder = trail::preview().filter(|path| path != &dir);
        let return_view = if let Some(folder) = folder {
            load(h, folder.clone()); // The departing history entry saves the open branch.
            if cur_dir() != folder { return; }
            Some(ReturnView::PreviousFolder)
        } else {
            super::branch_target().map(ReturnView::SameFolder)
        };
        set(h, false);
        ST.with_borrow_mut(|st| {
            let i = st.active;
            if let Some(tab) = st.tabs.get_mut(i) { tab.quick_nav_return = return_view; }
        });
    } else {
        let return_view = ST.with_borrow_mut(|st| {
            let i = st.active;
            st.tabs.get_mut(i)?.quick_nav_return.take()
        });
        match return_view {
            Some(ReturnView::PreviousFolder) => {
                nav(h, true);
                if !enabled() { set(h, true); }
            }
            Some(ReturnView::SameFolder(path)) => {
                set(h, true);
                unsafe { super::reopen(h, path); }
            }
            None => set(h, true),
        }
    }
}

pub(crate) fn breadcrumb(h: HWND, path: PathBuf) {
    let list = ST.with_borrow(|s| s.list);
    if !list.is_null() { unsafe { dismiss(list); } }
    load(h,path.clone());
    if !desk() && cur_dir() == path && (cfg!(feature="shell-preview") || temporary(list)) {
        restore(h,Style::Quick);
    }
}

const TIMER: usize = 0x6178;
const DELAY: u32 = 500;
struct Press {
    window: HWND,
    start: POINT,
    target: PathBuf,
    since: Instant,
}
thread_local! {
    static PRESS: std::cell::RefCell<Option<Press>> = const { std::cell::RefCell::new(None) };
}

pub(super) unsafe fn dismiss(list: HWND) {
    let overlay = GetDlgItem(list,ID);
    if !overlay.is_null() { DestroyWindow(overlay); }
}

pub(super) unsafe fn cancel(w: HWND) {
    if PRESS.with_borrow(|p| p.as_ref().is_some_and(|p| p.window == w)) {
        KillTimer(w,TIMER);
        PRESS.set(None);
    }
}

fn inside(x:i32,y:i32,dx:i32,dy:i32) -> bool {
    x.abs()<dx.max(1) && y.abs()<dy.max(1)
}

unsafe fn stationary(a:POINT,b:POINT) -> bool {
    inside(a.x-b.x,a.y-b.y,GetSystemMetrics(SM_CXDRAG),GetSystemMetrics(SM_CYDRAG))
}

unsafe fn begin(w:HWND,pt:POINT,path:PathBuf) {
    if let Some(prev) = PRESS.take() { KillTimer(prev.window,TIMER); }
    hover::cancel(w);
    PRESS.set(Some(Press {window:w,start:pt,target:path,since:Instant::now()}));
    SetTimer(w,TIMER,DELAY,None);
}

pub(crate) fn departing() -> Option<PathBuf> { LEAVING.take() }

pub(super) unsafe fn details(owner:HWND,path:PathBuf) {
    if enabled() { LEAVING.set(Some(path.clone())); }
    // load saves the departing history entry before switching the view.
    activate(owner,path.clone(),true);
    LEAVING.set(None);
    if cur_dir() == path { restore(owner,Style::Held); }
}

pub(super) unsafe fn folder_at(w:HWND,i:usize) -> Option<PathBuf> {
    let path = ST.with(|st| {
        let s = st.try_borrow().ok()?;
        let row = s.rows.get(i)?;
        (s.list==w && !row.hdr && (row.dir || jobs::is_archive(Path::new(&row.name)))).then(|| s.dir.join(&row.name))
    })?;
    if showing_drives() { return drive_at(i as isize); }
    (path.is_absolute() && !sh::is_portable(&path)).then_some(path)
}

pub(crate) unsafe fn resume(owner: HWND, list: HWND, i: usize) -> bool {
    if !temporary(list) || folder_at(list,i).is_none() { return false; }
    if !clicked(owner,list,i) {
        set(owner,true);
        super::start(owner,list,i);
    }
    true
}

pub(super) unsafe fn clicked(owner:HWND,list:HWND,i:usize) -> bool {
    let Some(press) = PRESS.take() else { return false };
    KillTimer(press.window,TIMER);
    if press.window!=list || press.since.elapsed()<Duration::from_millis(DELAY.into())
        || folder_at(list,i).as_ref()!=Some(&press.target) { return false; }
    details(owner,press.target);
    true
}

fn point(lp:isize) -> POINT { POINT {x:lp as i16 as i32,y:(lp>>16) as i16 as i32} }

unsafe fn expired(w:HWND) -> Option<POINT> {
    KillTimer(w,TIMER);
    let mut pt = POINT::default();
    if GetKeyState(1)<0 && GetCursorPos(&mut pt)!=0 && WindowFromPoint(pt)==w {
        ScreenToClient(w,&mut pt);
        if PRESS.with_borrow(|p| p.as_ref().is_some_and(|p| p.window==w && stationary(p.start,pt))) {
            return Some(pt);
        }
    }
    None
}

pub(crate) unsafe fn root(w:HWND,msg:u32,wp:usize,lp:isize) -> bool {
    if msg == WM_NCDESTROY && temporary(w) { TEMPORARY.set(std::ptr::null_mut()); }
    if desk() { return false; }
    match msg {
        WM_LBUTTONDOWN if wp & 0x1f == 1 && GetKeyState(18)>=0 && !ui::searching() && !recycle::visible() => {
            let pt = point(lp);
            if let Some((_,i)) = hover::root_item(w,pt) {
                if let Some(path) = folder_at(w,i) { begin(w,pt,path); }
            }
        }
        WM_TIMER if wp==TIMER => {
            if let Some(pt) = expired(w) {
                if let Some((_,i)) = hover::root_item(w,pt) {
                    let owner = GetParent(w);
                    if let Some(path) = PRESS.take().filter(|p| folder_at(w,i).as_ref()==Some(&p.target)).map(|p| p.target) {
                        SendMessageW(w,WM_CANCELMODE,0,0);
                        details(owner,path);
                    }
                }
            }
            return true;
        }
        WM_MOUSEMOVE => {
            if PRESS.with_borrow(|p| p.as_ref().is_some_and(|p| p.window==w && !stationary(p.start,point(lp)))) {
                cancel(w);
            }
        }
        WM_LBUTTONUP => { KillTimer(w,TIMER); }
        WM_NCDESTROY | WM_CANCELMODE | WM_KEYDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL |
        LVM_SETITEMCOUNT | WM_KILLFOCUS | WM_VSCROLL => cancel(w),
        _ => {}
    }
    false
}

fn folder(nav:&Nav,r:RECT,pt:POINT) -> Option<PathBuf> {
    let (c,row) = nav.hit(r,pt.x,pt.y)?;
    let col = nav.cols.get(c)?;
    let Body::Folder(rows) = &col.body else { return None };
    let entry = rows.get(row.checked_sub(1)?)?;
    entry.folder.then(|| col.path.join(&entry.name))
}

pub(super) unsafe fn panel(w:HWND,msg:u32,wp:usize,lp:isize,s:&mut Nav,r:RECT) -> bool {
    match msg {
        WM_LBUTTONDOWN if wp & 0x1f == 1 && GetKeyState(18)>=0 => {
            let pt = point(lp);
            if let Some(path) = folder(s,r,pt) { begin(w,pt,path); }
        }
        WM_TIMER if wp==TIMER => {
            if let Some(pt) = expired(w) {
                if let Some(p) = PRESS.take() {
                    if folder(s,r,pt).as_ref()==Some(&p.target) {
                        s.down = None;
                        details(s.owner,p.target);
                    }
                }
            }
            return true;
        }
        WM_LBUTTONUP => {
            if let Some(p) = PRESS.take() {
                KillTimer(p.window,TIMER);
                if p.window==w && p.since.elapsed()>=Duration::from_millis(DELAY.into())
                    && stationary(p.start,point(lp)) && folder(s,r,point(lp)).as_ref()==Some(&p.target) {
                    s.down = None;
                    details(s.owner,p.target);
                    return true;
                }
            }
        }
        WM_MOUSEMOVE => {
            if PRESS.with_borrow(|p| p.as_ref().is_some_and(|p| p.window==w && !stationary(p.start,point(lp)))) {
                cancel(w);
                s.down=None;
            }
        }
        ui::WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_CANCELMODE | WM_MOUSEWHEEL | WM_KEYDOWN | WM_SIZE => cancel(w),
        _ => {}
    }
    false
}

#[test]
fn moving_to_drag_threshold_cancels_a_hold() {
    assert!(inside(2,-3,4,4));
    assert!(!inside(-4,0,4,4));
    assert!(!inside(0,5,4,4));
}
