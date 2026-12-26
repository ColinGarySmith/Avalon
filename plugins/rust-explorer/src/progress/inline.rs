//! A transient tab for the window's current native transfer. It is independent
//! of folder history and never becomes a target for files dropped on a tab.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Gdi::{HDC, DT_CENTER};

fn window() -> HWND { WINDOW.load(Ordering::Relaxed) as HWND }

pub(crate) fn active() -> bool {
    let hw = window();
    !hw.is_null() && unsafe { !GetParent(hw).is_null() }
}

pub(super) unsafe fn dirty() {
    let chrome = ST.with(|s| s.try_borrow().ok().map_or(ptr::null_mut(), |st| st.tab));
    if !chrome.is_null() { InvalidateRect(chrome, ptr::null(), 0); }
}

pub(crate) fn tab_rect(width: i32) -> RECT {
    let right = width - ui::sc(10);
    ui::rc(right - ui::sc(126), ui::sc(3), right, ui::sc(25))
}

pub(crate) unsafe fn draw_tab(dc: HDC, width: i32) {
    if !active() { return; }
    let r = tab_rect(width);
    let visible = IsWindowVisible(window()) != 0;
    let colour = if visible { ui::pal().active } else { ui::pal().hover };
    ui::fill(dc, r, colour, 0);
    SNAP.with_borrow(|s| if let Some(s) = s {
        let what = if s.paused { paint::pause_label(true) } else if s.reconnecting { paint::reconnect_label() } else { &s.what };
        let mark = if s.paused { "Ⅱ " } else { "" };
        ui::text(dc, &format!("{mark}{what} {}%", s.pct), r, ui::pal().text, DT_CENTER);
        let length = (r.right - r.left) * s.pct.min(100) as i32 / 100;
        ui::fill(dc, ui::rc(r.left, r.bottom - ui::sc(2), r.left + length, r.bottom), ui::pal().accent, 0);
    });
}

pub(crate) unsafe fn fit_tab(host: HWND) {
    let hw = window();
    if hw.is_null() || GetParent(hw) != host { return; }
    let mut client = RECT::default();
    GetClientRect(host, &mut client);
    let width = crate::panes::width(client.right);
    let top = ui::sc(ui::CHROME_H);
    SetWindowPos(hw, HWND_TOP, 0, top, width, (client.bottom - top - ui::sc(ui::STATUS_H)).max(0), SWP_NOACTIVATE);
}

pub(super) unsafe fn reveal(hw: HWND) {
    fit_tab(GetParent(hw));
    ShowWindow(hw, SW_SHOWNOACTIVATE);
    dirty();
}

pub(crate) unsafe fn dismiss_tab() {
    if active() && IsWindowVisible(window()) != 0 {
        if GetFocus() == window() {
            if recycle::visible() { recycle::focus_list(); } else { SetFocus(ST.with_borrow(|st| st.list)); }
        }
        ShowWindow(window(), SW_HIDE);
        dirty();
    }
}

pub(crate) unsafe fn toggle_tab() {
    let hw = window();
    if IsWindowVisible(hw) != 0 { dismiss_tab(); }
    else {
        // The folder hosting the transfer is covered, but the other browser
        // can still be accepting text. Its input queue is shared with ours.
        let focus = GetFocus();
        let owner = GetParent(hw);
        let local = !focus.is_null() && GetWindowThreadProcessId(focus, ptr::null_mut())
            == GetWindowThreadProcessId(owner, ptr::null_mut());
        reveal(hw);
        if local && (focus == owner || IsChild(owner, focus) != 0) { SetFocus(hw); }
    }
}
