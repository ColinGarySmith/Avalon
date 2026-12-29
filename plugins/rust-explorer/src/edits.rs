//! rust-explorer: the subclassed edit boxes.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

fn viewed_folder() -> PathBuf {
    menus::quicknav::trail::preview().unwrap_or_else(cur_dir)
}

/// F4 / Ctrl+L / Alt+D: the address box, its text selected.
pub(super) fn address_focus() {
    let edit = ST.with_borrow(|st| st.edit);
    ui::set_asking(false);
    unsafe {
        SetWindowTextW(edit, w(&address_text(&viewed_folder())).as_ptr());
        ShowWindow(edit, SW_SHOW);
        SetFocus(edit);
    }
    put(edit, EM_SETSEL, 0, -1);
}

/// Updates the address box's search cue text and width for the active search scope.
pub(super) fn update_search_hint() {
    let (edit, tab) = ST.with_borrow(|st| (st.edit, st.tab));
    if !ui::look::COMPACT {
        let hint = w(&search_hint(ui::search_scope(), &viewed_folder()));
        unsafe { SendMessageW(edit, 0x1501, 1, hint.as_ptr() as isize) };
    }
    unsafe { InvalidateRect(edit, ptr::null(), 0); }
    ui::place_edit(tab);
    unsafe { InvalidateRect(tab, ptr::null(), 0) };
}

/// Search in the address field, retaining an active bin filter for refinement.
pub(super) fn search_focus() {
    let edit = ST.with_borrow(|st| st.edit);
    ui::set_asking(true);
    unsafe {
        let current = recycle::query().or_else(ui::search_query).unwrap_or_default();
        SetWindowTextW(edit, w(&current).as_ptr());
        SetFocus(edit);
        if !current.is_empty() { SendMessageW(edit, EM_SETSEL, 0, -1); }
    }
    ui::set_asking(true); // SetFocus ran the focus handlers; the box is still taking a search
    update_search_hint();
}

pub(crate) unsafe fn read_edit(edit: HWND) -> String {
    unsafe {
        let mut buf = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
        let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

/// Enter commits a search or opens the typed address. A bin filter is
/// already applied live, so accepting it only transfers keyboard focus.
pub(crate) unsafe fn submit(h: HWND, wp: WPARAM) {
    unsafe {
        let (edit, list) = ST.with_borrow(|st| (st.edit, st.list));
        if recycle::visible() && ui::asking() {
            if wp == 27 { SetWindowTextW(edit, w("").as_ptr()); }
            recycle::focus_list();
            return;
        }
        if wp == 13 {
            let text = read_edit(edit);
            let text = text.trim().trim_matches('"');
            if recycle::visible() && text.starts_with('?') {
                search_focus();
                SetWindowTextW(edit, w(text.trim_start_matches('?')).as_ptr());
                recycle::focus_list();
                return;
            }
            let query = if ui::asking() { Some(text.trim_start_matches('?')) } else { text.strip_prefix('?') };
            if let Some(q) = query {
                if !q.trim().is_empty() {
                    let folder = viewed_folder();
                    if folder != cur_dir() {
                        // Commit the visible folder so reopening the tab or refreshing results uses the same scope.
                        load(h, folder.clone());
                        if cur_dir() != folder { return; }
                    }
                    menus::quicknav::trail::close_overlay();
                    search(h, q.trim());
                    SetFocus(ST.with_borrow(|st| st.list));
                    return;
                }
            } else if is_this_pc_address(text) || text.eq_ignore_ascii_case(pc_label()) {
                load(h, THIS_PC.into());
            } else {
                open_path(h, PathBuf::from(text));
            }
        }
        SetWindowTextW(edit, w(&address_text(&cur_dir())).as_ptr()); // also undoes a bad path / Esc
        if recycle::visible() { recycle::focus_list(); } else { SetFocus(list); }
    }
}

/// Trace of icon drags, a few lines per drag.
pub(super) fn drag_log(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("rx-drag.log");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); }
}

/// Ctrl+Backspace in an edit box (it arrives as WM_CHAR 0x7F): deletes back to the start of the previous word.
pub(super) unsafe fn delete_word(h: HWND) {
    unsafe {
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
        if a == b {
            let n = GetWindowTextLengthW(h) as usize;
            let mut buf = vec![0u16; n + 1];
            GetWindowTextW(h, buf.as_mut_ptr(), n as i32 + 1);
            let mut i = a as usize;
            while i > 0 && buf[i - 1] == b' ' as u16 { i -= 1; }
            while i > 0 && buf[i - 1] != b' ' as u16 { i -= 1; }
            SendMessageW(h, EM_SETSEL, i, a as isize);
        }
        SendMessageW(h, EM_REPLACESEL, 1, w("").as_ptr() as isize);
    }
}

/// Rename box subclass: Ctrl+Backspace plus layered-desktop refresh while typing.
pub(super) unsafe extern "system" fn label_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_PAINT && !desk() && ui::paint_selection(h) { return 0; }
        if m == WM_WINDOWPOSCHANGING && !desk() {
            ui::clamp_rename_pos(lp);
        }
        if m == WM_CHAR && wp == 0x7F {
            delete_word(h);
            if desk() { desk_alpha::request_render(ST.with_borrow(|st| st.list)); }
            return 0;
        }
        if m == WM_LABEL_FULL {
            // the thumbnail view shows a shortened label: replace what the list put in the box with the whole name
            let (name, sel) = wm::LABEL_FULL.take(wp);
            SetWindowTextW(h, name.as_ptr());
            SendMessageW(h, EM_SETSEL, 0, sel as isize);
            return 1;
        }
        let r = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(LABEL_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp);
        if ui::look::COMPACT && !desk() && ui::selection_changed(m, wp) && GetFocus() == h {
            // EDIT also draws the selection directly during keyboard and mouse input.
            use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INVALIDATE, RDW_UPDATENOW};
            RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        }
        if desk() && matches!(m, WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_PASTE | WM_CUT) { desk_alpha::request_render(ST.with_borrow(|st| st.list)); }
        r
    }
}

/// Address bar subclass: Enter / Esc go to the main window, everything else is the normal edit control.
pub(super) unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if ui::look::COMPACT && m == WM_PAINT {
            if ui::asking() && GetWindowTextLengthW(h) == 0 {
                if recycle::visible() {
                    ui::paint_hint(h, recycle::search_hint());
                } else {
                    ui::paint_hint(h, &search_hint(ui::search_scope(), &viewed_folder()));
                }
                return 0;
            }
            if ui::paint_edit_selection(h) { return 0; }
        }
        if matches!(wp, 13 | 27) && matches!(m, WM_KEYDOWN | WM_CHAR) {
            if m == WM_KEYDOWN { PostMessageW(crate::panes::root(h), WM_GO, wp, 0); }
            return 0; // WM_CHAR swallowed so there is no beep
        }
        if m == WM_CHAR && wp == 0x7F { delete_word(h); return 0; }
        let result = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp);
        if ui::look::COMPACT && ui::selection_changed(m, wp) && GetFocus() == h {
            use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INVALIDATE, RDW_UPDATENOW};
            RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        }
        result
    }
}
