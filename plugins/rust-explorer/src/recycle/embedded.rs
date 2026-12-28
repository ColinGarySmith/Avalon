//! The Recycle Bin owns a separate virtual list, never filesystem rows. Keep
//! one lazy view per browser thread so the asynchronous loader always has a
//! stable destination, including while another tab is active.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::{GetFocus, SetFocus}, WindowsAndMessaging::*}};

thread_local! {
    static SAVED: RefCell<Option<crate::Place>> = const { RefCell::new(None) };
    static VIEW: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
}

/// Paint the themed frame before returning to the message loop on direct launch.
pub(crate) unsafe fn first_frame(win: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INVALIDATE, RDW_UPDATENOW, RDW_FRAME, RDW_ALLCHILDREN, RDW_NOERASE};
    RedrawWindow(win, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW | RDW_FRAME | RDW_ALLCHILDREN | RDW_NOERASE);
}

pub(crate) fn list_window() -> HWND { LIST.get() }

pub(crate) fn visible() -> bool {
    let view = VIEW.get();
    !view.is_null() && unsafe { GetWindowLongW(view, GWL_STYLE) as u32 & WS_VISIBLE != 0 }
}

pub(super) fn closed() { VIEW.set(ptr::null_mut()); }

pub(crate) unsafe fn display(parent: HWND, show: bool) {
    let mut view = VIEW.get();
    SAVED.set(None);
    if !show {
        if visible() {
            let focused = IsChild(view, GetFocus()) != 0;
            ShowWindow(view, SW_HIDE);
            KillTimer(view, TIMER_LOAD);
            if focused { SetFocus(crate::ST.with_borrow(|s| s.list)); }
        }
        return;
    }
    if view.is_null() {
        let class = w("RxBinPane");
        let inst = GetModuleHandleW(ptr::null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window::proc), hInstance: inst, lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed()
        });
        view = CreateWindowExW(WS_EX_CONTROLPARENT, class.as_ptr(), w(title()).as_ptr(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 0, 0, parent, ptr::null_mut(), inst, ptr::null());
        if view.is_null() { return; }
        VIEW.set(view);
    } else {
        QUERY.with_borrow_mut(String::clear);
        // A folder may have changed while its tab was hidden. Do not leave
        // previously selected items actionable during the new asynchronous scan.
        ALL.with_borrow_mut(Vec::clear);
        ui::apply(view);
        ui::reload(view);
    }
}

pub(crate) unsafe fn fit(x: i32, y: i32, width: i32, height: i32) {
    let view = VIEW.get();
    if view.is_null() || !crate::ST.with_borrow(|s| s.dir == Path::new(crate::BIN)) { return; }
    let opening = !visible();
    SetWindowPos(view, HWND_TOP, x, y, width, height, SWP_NOACTIVATE | SWP_NOCOPYBITS);
    if opening {
        ShowWindow(view, SW_SHOWNA);
        first_frame(view);
    }
}

pub(crate) unsafe fn focus_list() {
    if visible() { SetFocus(LIST.get()); }
}

/// The embedded view only filters the current user's already enumerated items.
/// Never pass a virtual folder to filesystem search or a machine-wide index.
pub(crate) fn filtering() -> bool {
    visible() && QUERY.with_borrow(|q| !q.is_empty())
}

pub(crate) fn query() -> Option<String> {
    if !visible() { return None; }
    QUERY.with_borrow(|s| (!s.is_empty()).then(|| s.clone()))
}

pub(crate) unsafe fn filter(value: String) {
    if !visible() || QUERY.with_borrow(|q| *q == value) { return; }
    SAVED.set(None);
    QUERY.set(value);
    ui::apply(VIEW.get());
}

pub(crate) fn save_place() -> crate::Place {
    use windows_sys::Win32::UI::Controls::{LVM_GETTOPINDEX, LVM_GETNEXTITEM, LVNI_FOCUSED};
    if let Some(place) = SAVED.with_borrow(Clone::clone) { return place; }
    let list = LIST.get();
    let top = crate::put(list, LVM_GETTOPINDEX, 0, 0) as i32;
    let focus = crate::put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
    let selected = ui::selected();
    ITEMS.with_borrow(|rows| crate::Place {
        query: query(),
        selected: Some(selected.iter().filter_map(|&i| rows.get(i).map(|item| item.info.clone())).collect()),
        scroll: Some(crate::TabScroll::DetailsTop(top)),
        anchor: rows.get(top as usize).map(|item| item.info.to_string_lossy().into_owned()),
        bin_focus: rows.get(focus as usize).map(|item| item.info.clone()),
        ..Default::default()
    })
}

pub(crate) unsafe fn refresh() {
    let place = save_place();
    SAVED.set(Some(place));
    ui::reload(VIEW.get());
}

pub(crate) unsafe fn restore_place(place: crate::Place) {
    QUERY.set(place.query.clone().unwrap_or_default());
    ui::apply(VIEW.get());
    SAVED.set(Some(place));
    if !LOADING.get() { restore_loaded(); }
    refresh_bar();
}

pub(super) unsafe fn restore_loaded() {
    use windows_sys::Win32::UI::Controls::{LVM_SETITEMSTATE, LVITEMW, LVIS_SELECTED, LVIS_FOCUSED};
    let Some(place) = SAVED.take() else { return };
    let list = LIST.get();
    ITEMS.with_borrow(|rows| {
        let mut top = match place.scroll { Some(crate::TabScroll::DetailsTop(i)) => i, _ => 0 };
        let mut paths = place.selected.unwrap_or_default();
        paths.sort_unstable();
        for (i, item) in rows.iter().enumerate() {
            if place.anchor.as_ref().is_some_and(|path| item.info.as_os_str() == path.as_str()) { top = i as i32; }
            let selected = paths.binary_search(&item.info).is_ok();
            let focused = place.bin_focus.as_ref() == Some(&item.info);
            if selected || focused {
                let mut state: LVITEMW = std::mem::zeroed();
                state.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                state.state = if selected { LVIS_SELECTED } else { 0 } | if focused { LVIS_FOCUSED } else { 0 };
                crate::put(list, LVM_SETITEMSTATE, i, &state as *const _ as isize);
            }
        }
        crate::navigate::tabs::restore_details_top(list, top);
    });
}

/// Leave the bin's own list in charge of Enter, Delete, Ctrl+A and search.
pub(crate) unsafe fn route_input(msg: &MSG) -> bool {
    if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_MOUSEWHEEL | WM_MOUSEHWHEEL)
        || !visible() || IsChild(VIEW.get(), msg.hwnd) == 0 { return false; }
    if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        use winrust_common::shortcuts::{self as sc, Action};
        let mods = sc::current_mods();
        let key = msg.wParam as u32;
        let frame = GetParent(VIEW.get());
        if sc::get(Action::ExplorerAddress).matches(mods, key) {
            crate::address_focus();
            return true;
        }
        if sc::get(Action::ExplorerSearch).matches(mods, key) {
            crate::search_focus();
            return true;
        }
        if sc::get(Action::ExplorerFullscreen).matches(mods, key) { return false; }
        if sc::get(Action::ExplorerNewTab).matches(mods, key) || sc::get(Action::ExplorerNextTab).matches(mods, key) {
            return crate::handlers::handle_list_key(frame, key, mods);
        }
        if sc::get(Action::ExplorerParent).matches(mods, key) && msg.hwnd == LIST.get() {
            crate::load(frame, crate::THIS_PC.into());
            return true;
        }
    }
    if msg.message == WM_KEYDOWN && msg.wParam == 27 && filtering() {
        filter(String::new());
        let tab = crate::ST.with_borrow(|st| st.tab);
        crate::ui::place_edit(tab);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(tab, ptr::null(), 0);
        return true;
    }
    if msg.message == WM_KEYDOWN && msg.wParam == 9 {
        crate::search_focus();
        return true;
    }
    if msg.message == WM_SYSKEYDOWN && msg.wParam == 0x73 {
        PostMessageW(GetAncestor(VIEW.get(), GA_ROOT), WM_CLOSE, 0, 0);
        return true;
    }
    if msg.message == WM_SYSKEYDOWN && matches!(msg.wParam, 0x25 | 0x27) {
        crate::nav(GetParent(VIEW.get()), msg.wParam == 0x25);
        return true;
    }
    if msg.message == WM_KEYDOWN && msg.wParam == 8 && msg.hwnd == LIST.get() {
        crate::nav(GetParent(VIEW.get()), true);
        return true;
    }
    TranslateMessage(msg);
    DispatchMessageW(msg);
    true
}

const ACTIONS: [usize; 4] = [RESTORE, EMPTY, DELETE, RESTORE_ALL];

pub(super) unsafe fn refresh_bar() {
    if visible() {
        let bar = crate::ST.with_borrow(|s| s.tab);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(bar, ptr::null(), 0);
    }
}

pub(crate) fn bar_glyph(i: usize) -> &'static str { paint::glyph(ACTIONS[i]) }
pub(crate) fn bar_label(i: usize) -> &'static str { paint::label(ACTIONS[i]) }

pub(crate) fn bar_enabled(i: usize) -> bool { visible() && paint::enabled(ACTIONS[i]) }

pub(crate) unsafe fn bar_action(index: Option<usize>) {
    let h = VIEW.get();
    let id = match index {
        Some(i) => ACTIONS[i],
        None => {
            let menu = CreatePopupMenu();
            for id in ACTIONS {
                if paint::enabled(id) {
                    crate::menu::item(menu, id, paint::glyph(id), paint::label(id), false);
                } else {
                    crate::menu::item_off(menu, id, paint::glyph(id), paint::label(id));
                }
            }
            crate::menu::track(h, menu) as usize
        }
    };
    if visible() && ACTIONS.contains(&id) && paint::enabled(id) { ui::command(h, id); }
}
