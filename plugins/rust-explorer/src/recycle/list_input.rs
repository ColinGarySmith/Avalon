//! Hit testing and background commands for the embedded Recycle Bin.
use super::*;
use crate::{menu, put, ui as browser};
use windows_sys::Win32::{Graphics::Gdi::ClientToScreen, UI::{
    Controls::*, Input::KeyboardAndMouse::SetFocus, Shell::DefSubclassProc, WindowsAndMessaging::*,
}};

impl Item {
    pub(super) fn display_name(&self) -> std::borrow::Cow<'_, str> {
        self.orig.file_name().unwrap_or(self.orig.as_os_str()).to_string_lossy()
    }
}

unsafe fn on_item(list: HWND, pt: POINT) -> bool {
    let mut hit = LVHITTESTINFO { pt, ..std::mem::zeroed() };
    let i = put(list, LVM_SUBITEMHITTEST, 0, &mut hit as *mut _ as isize);
    if i < 0 { return false; }
    if browser::preferences::full_row_select() { return true; }
    let mut row = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    put(list, LVM_GETITEMRECT, i as usize, &mut row as *mut _ as isize);
    ITEMS.with_borrow(|items| items.get(i as usize).is_some_and(|item| {
        browser::list_label_bounds(list, &item.display_name(), row)
            .is_some_and(|r| paint::inside(&r, pt.x, pt.y))
    }))
}

unsafe fn background_menu(list: HWND, mut at: POINT) {
    const REFRESH: usize = 1;
    let owner = GetParent(list);
    ClientToScreen(list, &mut at);
    let popup = CreatePopupMenu();
    menu::item(popup, REFRESH, "\u{E72C}", browser::refresh_label(), false);
    for id in [RESTORE_ALL, EMPTY] {
        let (glyph, label) = (paint::glyph(id), paint::label(id));
        if paint::enabled(id) { menu::item(popup, id, glyph, label, false); }
        else { menu::item_off(popup, id, glyph, label); }
    }
    match menu::track_at(owner, popup, Some(at)) as usize {
        REFRESH => embedded::refresh(),
        id @ (RESTORE_ALL | EMPTY) if paint::enabled(id) => ui::command(owner, id),
        _ => {}
    }
}

pub(super) unsafe extern "system" fn proc(list: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP) {
        let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        if !on_item(list, pt) {
            match m {
                WM_LBUTTONDOWN if !browser::preferences::full_row_select() => {
                    SetFocus(list);
                    let mut state: LVITEMW = std::mem::zeroed();
                    state.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                    put(list, LVM_SETITEMSTATE, usize::MAX, &state as *const _ as isize);
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => return DefSubclassProc(list, m, wp, lp),
                WM_RBUTTONUP => background_menu(list, pt),
                _ => {}
            }
            return 0;
        }
    }
    DefSubclassProc(list, m, wp, lp)
}
