//! Modeless, pane-owned Properties. No private message loop or browser state on workers.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::{Arc, Mutex}, io};
use windows_sys::Win32::Graphics::Gdi::*;
use ui::{rc, inside, pal};
mod scan;
mod model;
mod inspect;
mod draw;
mod labels;
mod input;
use input::Action;
pub(crate) use input::route;

const CLASS: &str = "AvalonProperties";
const WIDTH: i32 = 492;
const HEIGHT: i32 = 444;
type Pending = Arc<Mutex<Option<io::Result<PathBuf>>>>;

struct Sheet {
    owner: HWND,
    edit: HWND,
    brush: HBRUSH,
    font: Cell<isize>,
    dpi: Cell<u32>,
    paths: RefCell<Vec<PathBuf>>,
    work: RefCell<Arc<scan::Work>>,
    tab: Cell<usize>,
    scroll: Cell<usize>,
    changed: Cell<u32>,
    hot: Cell<Option<Action>>,
    key: Cell<Option<Action>>,
    pressed: Cell<Option<Action>>,
    error: RefCell<String>,
    waiting: RefCell<Option<Pending>>,
    close_after: Cell<bool>,
    loaded: Cell<bool>,
    active: Cell<bool>,
    requested: Cell<usize>,
    extras: RefCell<Vec<(String, String)>>,
    pin: Cell<Option<pins::Action>>,
    icon: Cell<i32>,
    buffer: Cell<HBITMAP>,
}

thread_local! { static OPEN: RefCell<HashMap<isize, Rc<Sheet>>> = RefCell::new(HashMap::new()); }

impl Sheet {
    fn px(&self, value: i32) -> i32 { (value * self.dpi.get() as i32 + 48) / 96 }

    unsafe fn resize(&self, h: HWND, dpi: u32, at: RECT) {
        self.dpi.set(dpi);
        let (width, height) = (self.px(WIDTH), self.px(HEIGHT));
        let dc = GetDC(h);
        let bm = CreateCompatibleBitmap(dc, width, height);
        ReleaseDC(h, dc);
        if !bm.is_null() { DeleteObject(self.buffer.replace(bm) as _); }
        let new = face(dpi);
        SendMessageW(self.edit, WM_SETFONT, new as usize, 1);
        DeleteObject(self.font.replace(new) as _);
        MoveWindow(self.edit, self.px(66), self.px(80), self.px(WIDTH-88), self.px(18), 1);
        SetWindowPos(h, ptr::null_mut(), at.left, at.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        InvalidateRect(h, ptr::null(), 0);
    }

    fn path(&self) -> PathBuf { self.paths.borrow()[0].clone() }

    fn editable(&self) -> bool {
        if !self.loaded.get() || self.waiting.borrow().is_some() { return false; }
        let paths = self.paths.borrow();
        if paths.len() != 1 || paths[0].parent().is_none() || paths[0].file_name().is_none() { return false; }
        self.meta().is_some_and(|m| m.file_attributes() & 1024 == 0)
    }

    fn meta(&self) -> Option<fs::Metadata> { self.work.borrow().view.lock().unwrap().meta.clone() }

    unsafe fn refresh(&self, h: HWND) {
        self.work.borrow().stop.store(true, Relaxed);
        self.work.replace(scan::Work::start(self.paths.borrow().clone()));
        self.loaded.set(false);
        self.requested.set(0);
        self.active.set(false);
        self.error.borrow_mut().clear();
        self.changed.set(0);
        self.scroll.set(0);
        self.extras.borrow_mut().clear();
        self.tab.set(0);
        ShowWindow(self.edit, SW_HIDE);
        SetWindowTextW(self.edit, w(&model::name(&self.path())).as_ptr());
        SetWindowTextW(h, w(&caption(&self.paths.borrow())).as_ptr());
        SetTimer(h, 1, 120, None);
        InvalidateRect(h, ptr::null(), 0);
    }

    unsafe fn tick(&self, h: HWND) {
        let result = self.waiting.borrow().as_ref().and_then(|done| done.lock().unwrap().take());
        if let Some(res) = result {
            self.waiting.take();
            match res {
                Ok(new) => {
                    let old = self.path();
                    if old.as_os_str() != new.as_os_str() {
                        record_rename(&old, &model::name(&new));
                    }
                    self.paths.borrow_mut()[0] = new;
                    if IsWindow(self.owner) != 0 { PostMessageW(self.owner, WM_APP, 0, 0); }
                    if self.close_after.get() { DestroyWindow(h); return; }
                    self.refresh(h);
                }
                Err(e) => {
                    self.error.replace(e.to_string());
                    EnableWindow(self.edit, 1);
                }
            }
        }
        let work = self.work.borrow().clone();
        let (ready, done, extra) = {
            let mut view = work.view.lock().unwrap();
            (view.meta.is_some() || view.finished, view.finished, view.extra.remove(&self.tab.get()))
        };
        if ready && !self.loaded.replace(true) {
            let dir = self.meta().is_some_and(|m| m.is_dir());
            if self.paths.borrow().len() == 1 { self.icon.set(icon_of(&self.path(), dir)); }
            if self.editable() && self.tab.get() == 0 {
                EnableWindow(self.edit, 1);
                ShowWindow(self.edit, SW_SHOWNA);
            }
        }
        if let Some(rows) = extra {
            self.extras.replace(rows);
            self.active.set(false);
            self.requested.set(self.requested.get() & !(1 << self.tab.get()));
        }
        if done && self.waiting.borrow().is_none() && !self.active.get() { KillTimer(h, 1); }
        InvalidateRect(h, ptr::null(), 0);
    }
}

unsafe fn face(dpi: u32) -> isize {
    let px = if ui::look::COMPACT { ui::look::FONT } else { 12 };
    CreateFontW(-((px * dpi as i32 + 48)/96), 0,0,0,400,0,0,0,1,0,0,5,0,w(ui::ui_face()).as_ptr()) as isize
}

fn caption(paths: &[PathBuf]) -> String {
    let name = if paths.len() == 1 { model::name(&paths[0]) } else { format!("{} {}", paths.len(), labels::items()) };
    format!("{}  ·  {}", name, properties_label())
}

pub(crate) fn open(owner: HWND, paths: &[PathBuf]) {
    unsafe {
        let existing = OPEN.with_borrow(|all| all.iter().find_map(|(&k, p)| (p.owner == owner && *p.paths.borrow() == paths).then_some(k)));
        if let Some(k) = existing { SetForegroundWindow(k as HWND); return; }
        let instance = GetModuleHandleW(ptr::null());
        let class = w(CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..Default::default() });
        let mut r = RECT::default();
        GetWindowRect(owner, &mut r);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut info);
        let area = info.rcWork;
        let dpi = GetDpiForWindow(owner).max(96);
        let sc = |v: i32| (v * dpi as i32 + 48) / 96;
        let (width, height) = (sc(WIDTH), sc(HEIGHT));
        let x = ((r.left + r.right - width) / 2).clamp(area.left, (area.right - width).max(area.left));
        let y = ((r.top + r.bottom - height) / 2).clamp(area.top, (area.bottom - height).max(area.top));
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), w(&caption(paths)).as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN, x, y, width, height, GetAncestor(owner, GA_ROOT),
            ptr::null_mut(), instance, ptr::null());
        if h.is_null() { return; }
        let font = face(dpi);
        let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            sc(66), sc(80), sc(WIDTH-88), sc(18), h, 1 as _, instance, ptr::null());
        windows_sys::Win32::UI::Shell::SetWindowSubclass(edit, Some(edit_proc), 1, 0);
        SendMessageW(edit, WM_SETFONT, font as usize, 0);
        SendMessageW(edit, EM_SETLIMITTEXT, 255, 0);
        let dc = GetDC(h);
        let buffer = CreateCompatibleBitmap(dc, width, height);
        ReleaseDC(h, dc);
        let sheet = Rc::new(Sheet {
            owner, edit, brush: CreateSolidBrush(ui::pill()), font: Cell::new(font), dpi: Cell::new(dpi), paths: RefCell::new(paths.to_vec()),
            work: RefCell::new(scan::Work::start(paths.to_vec())), tab: Cell::new(0), scroll: Cell::new(0),
            changed: Cell::new(0), hot: Cell::new(None), key: Cell::new(None), pressed: Cell::new(None),
            error: RefCell::new(String::new()), waiting: RefCell::new(None), close_after: Cell::new(false),
            loaded: Cell::new(false), active: Cell::new(false), requested: Cell::new(0), extras: RefCell::new(Vec::new()),
            pin: Cell::new(None), icon: Cell::new(-1), buffer: Cell::new(buffer),
        });
        OPEN.with_borrow_mut(|all| all.insert(h as isize, sheet));
        SetWindowTextW(edit, w(&model::name(&paths[0])).as_ptr());
        ui::dark_title(h);
        SetTimer(h, 1, 120, None);
        ShowWindow(h, SW_SHOWNORMAL);
        SetForegroundWindow(h);
        SetFocus(h);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(s) = OPEN.with_borrow(|all| all.get(&(h as isize)).cloned()) else { return DefWindowProcW(h, msg, wp, lp) };
    match msg {
        WM_ACTIVATE => { InvalidateRect(h, ptr::null(), 0); if !s.edit.is_null() { InvalidateRect(s.edit, ptr::null(), 0); } }
        WM_DPICHANGED if lp != 0 => s.resize(h, (wp & 0xFFFF) as u32, *(lp as *const RECT)),
        WM_TIMER => s.tick(h),
        WM_PAINT => s.paint(h),
        WM_ERASEBKGND => return 1,
        WM_CLOSE => { if s.waiting.borrow().is_none() { DestroyWindow(h); } }
        WM_NCDESTROY => {
            OPEN.with_borrow_mut(|all| all.remove(&(h as isize)));
            s.work.borrow().stop.store(true, Relaxed);
            KillTimer(h, 1);
            for obj in [s.buffer.get() as HGDIOBJ, s.font.get() as _, s.brush as _] { DeleteObject(obj); }
            return DefWindowProcW(h, msg, wp, lp);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            SetTextColor(wp as _, pal().text);
            SetBkColor(wp as _, ui::pill());
            return s.brush as isize;
        }
        WM_COMMAND if lp as HWND == s.edit => { InvalidateRect(h, ptr::null(), 0); }
        WM_NCHITTEST => {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ScreenToClient(h, &mut pt);
            return if pt.y < s.px(30) && pt.x < s.px(WIDTH-40) { HTCAPTION as isize } else { HTCLIENT as isize };
        }
        WM_NCLBUTTONDBLCLK => return 0,
        WM_SETCURSOR if wp as HWND == h => { SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW)); return 1; }
        _ => return s.message(h, msg, wp, lp),
    }
    0
}


unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: usize, lp: isize, _: usize, _: usize) -> isize {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    if msg == WM_PAINT && ui::paint_edit_selection(h) { return 0; }
    let result = DefSubclassProc(h, msg, wp, lp);
    if ui::selection_changed(msg, wp) || matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
        InvalidateRect(h, ptr::null(), 0);
        InvalidateRect(GetParent(h), ptr::null(), 0);
    }
    result
}
