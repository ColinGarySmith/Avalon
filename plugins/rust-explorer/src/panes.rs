//! Optional second browser. Each browser keeps its own virtual list, tabs, history,
//! selection and worker queues. Only the host owns the frame and divider.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Gdi::HDC;
use std::{cell::Cell, os::windows::io::AsRawHandle, process::{Child, Command}};
use windows_sys::Win32::System::Threading::{RegisterWaitForSingleObject, UnregisterWait, WT_EXECUTEONLYONCE};

pub(crate) mod task_tabs;

const READY: u32 = WM_APP + 0x361;
const EXITED: u32 = READY + 1;
const TOGGLE: u32 = READY + 2;
const FOCUS_LIST: u32 = READY + 3;
const SPLIT_CHANGED: u32 = READY + 5;
const SYNC_TITLE: u32 = READY + 6;
const PALETTE_CHANGED: u32 = READY + 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode { Left, Split, Right }

thread_local! {
    static HOST: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static RIGHT: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static CHILD: RefCell<Option<Worker>> = const { RefCell::new(None) };
    // The two browsers own their own controls. Collapse by parking the other
    // browser so no navigation, re-enumeration or selection replay is needed.
    static MODE: Cell<Mode> = const { Cell::new(Mode::Left) };
    static RATIO: Cell<i32> = const { Cell::new(500) };
    static DRAG: Cell<bool> = const { Cell::new(false) };
    static CLOSING: Cell<bool> = const { Cell::new(false) };
}

struct Worker { process: Child, wait: HANDLE }
impl Drop for Worker {
    fn drop(&mut self) {
        if !self.wait.is_null() { unsafe { UnregisterWait(self.wait); } }
    }
}

pub(super) fn embedded() -> bool { !HOST.get().is_null() }
pub(super) fn enabled() -> bool { MODE.get() == Mode::Split }
pub(super) fn right_only() -> bool { MODE.get() == Mode::Right && !embedded() }

pub(super) fn parked() -> bool { right_only() || (embedded() && MODE.get() == Mode::Left) }

unsafe fn sync_title(host: HWND) {
    if right_only() {
        let mut buf = [0u16; 2048];
        GetWindowTextW(RIGHT.get(), buf.as_mut_ptr(), buf.len() as i32);
        SetWindowTextW(host, buf.as_ptr());
    } else {
        SetWindowTextW(host, w(&address_text(&cur_dir())).as_ptr());
    }
}

unsafe fn change_split(host: HWND, from_right: bool) {
    let right = RIGHT.get();
    if right.is_null() || CLOSING.get() || IsWindowEnabled(right) == 0 { return; }
    let focus = GetFocus();
    let active_right = if focus.is_null() || focus == host { from_right }
        else { focus == right || IsChild(right, focus) != 0 };
    let next = match (MODE.get(), active_right) {
        (Mode::Split, true) => Mode::Right,
        (Mode::Split, false) => Mode::Left,
        _ => Mode::Split,
    };
    MODE.set(next);
    if next == Mode::Left { ShowWindow(right, SW_HIDE); }
    PostMessageW(right, SPLIT_CHANGED, (next == Mode::Split) as usize, (next == Mode::Right) as isize);
    relayout(host);
    sync_title(host);
    if next == Mode::Right && (focus.is_null() || focus == host) {
        PostMessageW(right, FOCUS_LIST, 0, 0);
    }
}

pub(super) unsafe fn create_browser(inst: HINSTANCE, class: *const u16) -> HWND {
    if let Some(value) = env::args().find_map(|s| s.strip_prefix("--pane-host=").map(str::to_owned)) {
        let owner = value.parse::<usize>().unwrap_or_default() as HWND;
        let mut buf = [0u16; 48];
        let n = GetClassNameW(owner, buf.as_mut_ptr(), 48).max(0) as usize;
        if !buf[..n].iter().copied().eq("RustExplorer".encode_utf16()) || GetWindowLongW(owner, GWL_STYLE) as u32 & WS_CHILD != 0 {
            return ptr::null_mut();
        }
        HOST.set(owner);
        MODE.set(Mode::Split);
        let right = CreateWindowExW(0, class, ptr::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0, 0, 1, 1, owner, ptr::null_mut(), inst, ptr::null());
        if !right.is_null() { PostMessageW(owner, READY, right as usize, 0); }
        right
    } else {
        let r = winrust_common::place::centered(ui::sc(1000), ui::sc(660));
        CreateWindowExW(0, class, ptr::null(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            r.x, r.y, r.w, r.h, ptr::null_mut(), ptr::null_mut(), inst, ptr::null())
    }
}

pub(super) unsafe fn root(h: HWND) -> HWND {
    let host = HOST.get();
    if !host.is_null() && IsChild(host, h) != 0 {
        let mut current = h;
        while GetParent(current) != host && !current.is_null() { current = GetParent(current); }
        return current;
    }
    GetAncestor(h, GA_ROOT)
}

unsafe extern "system" fn exited(ctx: *mut std::ffi::c_void, _: bool) {
    unsafe { PostMessageW(ctx, EXITED, 0, 0); }
}

unsafe fn spawn(host: HWND) -> std::io::Result<Worker> {
    let dir = cur_dir();
    let mut command = Command::new(env::current_exe()?);
    command.arg("--new-window").arg(format!("--pane-host={}", host as usize));
    if this_pc(&dir) || dir == Path::new(BIN) { command.arg(THIS_PC); }
    else { command.arg(dir); }
    let mut process = command.spawn()?;
    let mut wait = ptr::null_mut();
    if RegisterWaitForSingleObject(&mut wait, process.as_raw_handle(), Some(exited), host, u32::MAX, WT_EXECUTEONLYONCE) == 0 {
        let err = std::io::Error::last_os_error();
        let _ = process.kill();
        let _ = process.wait();
        return Err(err);
    }
    Ok(Worker { process, wait })
}

pub(super) unsafe fn toggle(h: HWND) {
    if embedded() { PostMessageW(HOST.get(), TOGGLE, h as usize, 0); return; }
    if !RIGHT.get().is_null() { change_split(h, false); return; }
    if CHILD.with_borrow(Option::is_some) { return; }
    match spawn(h) {
        Ok(worker) => CHILD.set(Some(worker)),
        Err(e) => warn(h, &e.to_string()),
    }
}

pub(super) unsafe fn shortcut(browser: HWND, msg: &MSG) -> bool {
    use winrust_common::shortcuts::{Action, current_mods, get};
    if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) || root(msg.hwnd) != browser || IsWindowEnabled(browser) == 0 { return false; }
    let mods = current_mods();
    let vk = msg.wParam as u32;
    if get(Action::ExplorerDualPane).matches(mods, vk) {
        if msg.lParam & (1 << 30) == 0 { toggle(browser); }
        return true;
    }
    if enabled() && get(Action::ExplorerSwitchPane).matches(mods, vk) {
        let target = if embedded() { HOST.get() } else { RIGHT.get() };
        PostMessageW(target, FOCUS_LIST, 0, 0);
        return true;
    }
    false
}

fn left_width(total: i32, gap: i32, min: i32, ratio: i32) -> i32 {
    let available = (total - gap).max(0);
    let floor = min.min(available / 2);
    ((available * ratio + 500) / 1000).clamp(floor, available - floor)
}

pub(super) fn width(total: i32) -> i32 {
    if right_only() { return 0; }
    if !enabled() || embedded() { total } else { left_width(total, ui::sc(6), ui::sc(350), RATIO.get()) }
}

pub(super) unsafe fn position(total: i32, height: i32) {
    let right = RIGHT.get();
    if MODE.get() == Mode::Left || right.is_null() || total == 0 || height == 0 { return; }
    let x = if right_only() { 0 } else { width(total) + ui::sc(6) };
    SetWindowPos(right, ptr::null_mut(), x, 0, (total - x).max(1), height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

pub(super) unsafe fn paint_divider(dc: HDC, rect: &mut RECT) {
    if !enabled() || embedded() { return; }
    rect.right = width(rect.right);
    ui::fill(dc, RECT { left: rect.right, right: rect.right + ui::sc(6), ..*rect }, ui::pal().line, 0);
}

// The other browser is a separate process. Let its own UI thread
// rescan the open branch after undo restores a moved source or redo removes it.
const REPLAY_CHANGED: u32 = READY + 7;
pub(super) unsafe fn replay_changed() {
    let peer = if embedded() { HOST.get() } else { RIGHT.get() };
    if !peer.is_null() { PostMessageW(peer, REPLAY_CHANGED, 0, 0); }
}

pub(super) unsafe fn update_other_theme() {
    let peer = if embedded() { HOST.get() } else { RIGHT.get() };
    if !peer.is_null() { PostMessageW(peer, PALETTE_CHANGED, 0, 0); }
}

unsafe fn relayout(h: HWND) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    ui::layout_children(rc.right, rc.bottom);
    InvalidateRect(h, ptr::null(), 0);
}

unsafe fn on_grip(h: HWND, x: i32) -> bool {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    let start = width(rc.right);
    (start..start + ui::sc(6)).contains(&x)
}

pub(super) unsafe fn message(h: HWND, m: u32, wp: usize, lp: isize) -> Option<isize> {
    if let Some(r) = ui::caption_message(h, m, wp, lp) { return Some(r); }
    match m {
        msg if msg!=0 && msg==winrust_common::avalon_tabs::activate_message() => task_tabs::activate(h,msg,wp,lp),
        WM_NCDESTROY => { task_tabs::clear(h); return None; }
        READY => {
            let right = wp as HWND;
            let mut pid = 0;
            GetWindowThreadProcessId(right, &mut pid);
            if GetParent(right) == h && CHILD.with_borrow(|c| c.as_ref().is_some_and(|p| p.process.id() == pid)) {
                RIGHT.set(right);
                MODE.set(Mode::Split);
                relayout(h);
                if CLOSING.get() { PostMessageW(right, WM_CLOSE, 0, 0); }
            }
        }
        EXITED => {
            if CHILD.with_borrow_mut(|c| c.as_mut().is_some_and(|p| p.process.try_wait().ok().flatten().is_some())) {
                CHILD.take();
                MODE.set(Mode::Left);
                RIGHT.set(ptr::null_mut());
                sync_title(h);
                relayout(h);
                if CLOSING.replace(false) { PostMessageW(h, WM_CLOSE, 0, 0); }
                else { SetFocus(ST.with_borrow(|st| st.list)); }
            }
        }
        REPLAY_CHANGED => {
            crate::menus::quicknav::transfer::destination_changed(&cur_dir());
        }
        PALETTE_CHANGED => {
            ui::preferences::reload_colours();
            ui::restyle(h);
        }
        TOGGLE if !embedded() && wp as HWND == RIGHT.get() => change_split(h, true),
        SPLIT_CHANGED if embedded() => {
            MODE.set(if wp != 0 { Mode::Split } else if lp != 0 { Mode::Right } else { Mode::Left });
            InvalidateRect(ST.with_borrow(|s| s.tab), ptr::null(), 0);
        }
        WM_SETTEXT if embedded() => {
            let result = DefWindowProcW(h, m, wp, lp);
            PostMessageW(HOST.get(), SYNC_TITLE, 0, 0);
            return Some(result);
        }
        SYNC_TITLE if right_only() => sync_title(h),
        WM_SETFOCUS if right_only() => { PostMessageW(RIGHT.get(), FOCUS_LIST, 0, 0); }
        FOCUS_LIST if !parked() => {
            if recycle::visible() { recycle::focus_list(); } else { SetFocus(ST.with_borrow(|st| st.list)); }
        }
        WM_CLOSE if CHILD.with_borrow(Option::is_some) => {
            let right = RIGHT.get();
            if right.is_null() { CLOSING.set(true); }
            else if IsWindowEnabled(right) != 0 {
                CLOSING.set(true);
                PostMessageW(right, WM_CLOSE, 0, 0);
            }
        }
        WM_DPICHANGED_AFTERPARENT if embedded() => {
            ui::set_dpi(GetDpiForWindow(h));
            ui::restyle(h);
            relayout(h);
        }
        _ if !enabled() || embedded() => return None,
        WM_SETCURSOR if wp == h as usize => {
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            if !on_grip(h, pt.x) { return None; }
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
            return Some(1);
        }
        WM_LBUTTONDOWN if on_grip(h, lp as i16 as i32) => {
            DRAG.set(true);
            SetCapture(h);
        }
        WM_MOUSEMOVE if DRAG.get() => {
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rect);
            let x = lp as i16 as i32;
            let ratio = (x * 1000 / (rect.right - ui::sc(6)).max(1)).clamp(0, 1000);
            if RATIO.replace(ratio) != ratio { relayout(h); }
        }
        WM_LBUTTONUP if DRAG.replace(false) => { ReleaseCapture(); }
        WM_CAPTURECHANGED => { DRAG.set(false); return None; }
        _ => return None,
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::left_width;

    #[test]
    fn splitter_respects_minimums_and_recovers_after_a_narrow_resize() {
        assert_eq!(left_width(1006, 6, 350, 500), 500);
        assert_eq!(left_width(1006, 6, 350, 900), 650);
        assert_eq!(left_width(506, 6, 350, 100), 250);
        assert_eq!(left_width(0, 6, 350, 500), 0);
    }
}
