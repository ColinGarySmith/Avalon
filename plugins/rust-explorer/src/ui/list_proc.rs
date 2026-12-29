#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::WM_MOUSELEAVE;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{TRACKMOUSEEVENT, TME_LEAVE, TrackMouseEvent}};

/// The list row under the pointer (-1: none), kept by the list's subclass.
pub fn row_hot() -> isize { ROWHOT.get() }

/// Repaints one row (hover moved on or off it).
pub(crate) unsafe fn redraw_row(list: HWND, i: isize) {
    if i < 0 { return; }
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, i as usize, &mut r as *mut _ as isize) != 0 {
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(list, &mut cr);
        InvalidateRect(list, &rc(0, r.top, cr.right, r.bottom), 0);
    }
}

/// Column header, drawn by hand: bar colour, white / dim title, a sort arrow on the sorted column. The header reports its
/// custom draw to its parent, the list, so the hook sits on the list.
pub(crate) unsafe extern "system" fn list_sub(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if m == super::scrollbar::AFTER_TRACK {
        super::scrollbar::repaint(h, m, wp);
        return 0;
    }
    if look::COMPACT && !desk() && matches!(m, WM_VSCROLL | WM_HSCROLL) && wp as u16 == SB_THUMBTRACK as u16 {
        PostMessageW(h, super::scrollbar::AFTER_TRACK, 0, 0);
    }
    if (crate::menus::quicknav::enabled() || crate::menus::quicknav::hold::temporary(h))
        && crate::menus::quicknav::hold::root(h,m,wp,lp) { return 0; }
    if crate::menus::quicknav::enabled() {
        if crate::menus::quicknav::trail::root(h,m,wp,lp) { return 0; }
        if crate::menus::quicknav::hover::root(h,m,wp,lp) { return 0; }
        let child = GetDlgItem(h, crate::menus::quicknav::ID);
        if !child.is_null() {
            if m == WM_NOTIFY && lp != 0 {
                let header = &*(lp as *const NMHDR);
                if header.code == TTN_SHOW { return 1; } // the native label spans the covered columns
            }
            if m == WM_SIZE { crate::menus::quicknav::resize(child); }
            if matches!(m, WM_SHOWWINDOW | WM_LBUTTONDOWN | WM_RBUTTONDOWN)
                || m==LVM_SETITEMCOUNT && !crate::menus::quicknav::transfer::same_root(child) { DestroyWindow(child); }
        }
    }
    if matches!(m, WM_SIZE | WM_SHOWWINDOW | LVM_SETITEMCOUNT | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_VSCROLL | WM_HSCROLL) {
        let panel = GetDlgItem(h, crate::menus::column::PANEL_ID);
        if !panel.is_null() { DestroyWindow(panel); }
    }
    if m == WM_LBUTTONDBLCLK && (preferences::action_column() || crate::menus::quicknav::enabled()) && !desk() { return 0; }
    let grouped = matches!(m, WM_PAINT | WM_SIZE | WM_MOUSEMOVE | WM_MOUSELEAVE)
        && ST.with(|c| c.try_borrow().is_ok_and(|st| st.glist == h && st.grouped_icons));
    if m == WM_PAINT && viewmode::small() && !grouped { crate::listing::small_columns(h); }
    if matches!(m, LVM_SETITEMCOUNT | WM_NCHITTEST) && ST.with(|c| c.try_borrow().is_ok_and(|s| s.main_list == h || s.glist == h)) {
        if m == LVM_SETITEMCOUNT && marquee_active(h) { finish_margin_drag(h, true, None); }
        let result = DefSubclassProc(h, m, wp, lp);
        if m == LVM_SETITEMCOUNT {
            crate::listing::small_columns(h); // a new row count resets them
            if SendMessageW(h, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize { fit_browser_columns(h); } // the new row count may have added or removed the scrollbar
        } else if result == HTCLIENT as isize {
            // Margins do not belong to a row: they pass through to the window, which starts the margin drag or opens
            // the folder menu. The grouped icon view keeps the right margin only.
            let mut pt = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(h, &mut pt);
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(h, &mut cr);
            if custom_rows(h) {
                if !point_on_row(h, cr, pt) { return HTTRANSPARENT as isize; }
            } else if grid_view(h) {
                if !point_on_grid(h, cr, pt) { return HTTRANSPARENT as isize; }
            } else if pt.x >= columns_right(cr.right) { return HTTRANSPARENT as isize; }
        }
        return result;
    }
    if (m == WM_MOUSEMOVE || m == WM_LBUTTONUP || m == WM_CAPTURECHANGED) && marquee_active(h) {
        let pt = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
        match m {
            WM_MOUSEMOVE => { move_margin_drag(h, pt); }
            WM_LBUTTONUP => { finish_margin_drag(h, true, Some(pt)); }
            _ => { finish_margin_drag(h, false, None); }
        }
        return 0;
    }
    if m == WM_ERASEBKGND && NAV_DRAG.get().is_some() {
        return 1; // LVS_EX_DOUBLEBUFFER paints the full background; skipping erase eliminates resize flicker
    }
    if m == WM_STYLECHANGING && wp == GWL_STYLE as usize && NAV_DRAG.get().is_some() {
        (*(lp as *mut STYLESTRUCT)).styleNew &= !WS_HSCROLL;
    }
    if m == WM_CTLCOLOREDIT {
        let dc = wp as HDC;
        SetTextColor(dc, pal().text);
        SetBkColor(dc, pill());
        if BRUSH.get() == 0 { BRUSH.set(CreateSolidBrush(pill()) as isize); }
        return BRUSH.get();
    }
    if matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_RBUTTONUP) && custom_rows(h) && !preferences::full_row_select() {
        let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(h, &mut cr);
        if !point_on_row(h, cr, pt) {
            match m {
                WM_LBUTTONDOWN => start_margin_drag(h, pt),
                WM_RBUTTONUP => {
                    let mut at = pt;
                    ClientToScreen(h, &mut at);
                    bg_menu(GetParent(h), Some(at));
                }
                _ => {}
            }
            return 0;
        }
    }
    if m == WM_LBUTTONDOWN || m == WM_LBUTTONDBLCLK || m == WM_LBUTTONUP {
        // grouped icon view: a date heading (chevron, name or the rest of its band) folds its group on one click
        let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
        if ST.with(|c| c.try_borrow().is_ok_and(|st| st.grouped_icons && st.glist == h)) {
            if let Some(b) = heading_at(h, x, y) {
                if m == WM_LBUTTONDOWN { SetFocus(h); toggle_icon_group(h, b); }
                return 0; // the second press of a double click must not fold it back
            }
        }
        // touch double-taps in margins/gaps can still reach SysListView32; ignore if outside every card (#1292)
        if m == WM_LBUTTONDBLCLK {
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(h, &mut cr);
            let pt = POINT { x, y };
            let grouped = ST.with(|c| c.try_borrow().is_ok_and(|st| st.grouped_icons && st.glist == h));
            let miss = if custom_rows(h) {
                !point_on_row(h, cr, pt)
            } else if grid_view(h) {
                !point_on_grid(h, cr, pt)
            } else if grouped {
                let mut ht: LVHITTESTINFO = std::mem::zeroed();
                ht.pt = pt;
                SendMessageW(h, LVM_HITTEST, 0, &mut ht as *mut _ as isize) < 0
            } else {
                false
            };
            if miss { return 0; }
        }
    }
    if m == WM_MOUSEMOVE {
        let (mx, my) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        let mut moved = false;
        // Grouped icon cells are painted by ComCtl32. Invalidating native cell rectangles on hover
        // can erase other cells in the same group during a partial repaint.
        if !grouped {
            let pt = POINT { x: mx, y: my };
            let mut ht = LVHITTESTINFO { pt, ..std::mem::zeroed() };
            let mut i = SendMessageW(h, LVM_HITTEST, 0, &mut ht as *mut _ as isize);
            if custom_rows(h) {
                let mut cr = RECT::default();
                GetClientRect(h, &mut cr);
                if !point_on_row(h, cr, pt) { i = -1; }
            }
            let old = ROWHOT.replace(i);
            moved = old != i;
            if moved { redraw_row(h, old); redraw_row(h, i); }
        }
        let hb = if grouped { heading_at(h, mx, my).map_or(-1, |b| b as isize) } else { -1 };
        if HDRHOT.replace(hb) != hb {
            moved = true;
            InvalidateRect(h, ptr::null(), 0);
        }
        if moved {
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
        }
    } else if m == WM_MOUSELEAVE {
        if !grouped { redraw_row(h, ROWHOT.replace(-1)); }
        if HDRHOT.replace(-1) != -1 { InvalidateRect(h, ptr::null(), 0); }
    } else if m == WM_SETFOCUS || m == WM_KILLFOCUS {
        InvalidateRect(h, ptr::null(), 0); // the selection is accent-coloured only while the list has the focus
    }
    if m == WM_NOTIFY {
        let nm = &*(lp as *const NMCUSTOMDRAW);
        let hdr = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
        if nm.hdr.hwndFrom == hdr && nm.hdr.code == NM_CUSTOMDRAW {
            return match nm.dwDrawStage {
                CDDS_PREPAINT => {
                    let b = CreateSolidBrush(pal().bg); // the bar behind the columns too
                    // Include the unused strip beyond the Size column on partial repaints.
                    let mut bounds = nm.rc;
                    if look::COMPACT { GetClientRect(hdr, &mut bounds); }
                    FillRect(nm.hdc, &bounds, b);
                    DeleteObject(b);
                    if look::COMPACT { (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize }
                    else { CDRF_NOTIFYITEMDRAW as isize }
                }
                CDDS_POSTPAINT if look::COMPACT => {
                    let count = SendMessageW(hdr, HDM_GETITEMCOUNT, 0, 0);
                    let mut last: RECT = std::mem::zeroed();
                    let mut bounds: RECT = std::mem::zeroed();
                    GetClientRect(hdr, &mut bounds);
                    if count > 0 && SendMessageW(hdr, HDM_GETITEMRECT, (count - 1) as usize, &mut last as *mut _ as isize) != 0
                        && last.right < bounds.right {
                        fill(nm.hdc, rc(last.right, 0, bounds.right, bounds.bottom), pal().bg, 0);
                    }
                    CDRF_DODEFAULT as isize
                }
                CDDS_ITEMPREPAINT => {
                    let (dc, r, i) = (nm.hdc, nm.rc, nm.dwItemSpec);
                    let b = CreateSolidBrush(pal().bg);
                    FillRect(dc, &r, b);
                    DeleteObject(b);
                    fill(dc, rc(r.right - 1, r.top + sc(8), r.right, r.bottom - sc(8)), pal().line, 0);
                    let mut buf = [0u16; 128];
                    let mut it: HDITEMW = std::mem::zeroed();
                    it.mask = HDI_TEXT;
                    it.pszText = buf.as_mut_ptr();
                    it.cchTextMax = 128;
                    SendMessageW(hdr, HDM_GETITEMW, i, &mut it as *mut _ as isize);
                    let drives = ST.with(|s| s.try_borrow().is_ok_and(|s| this_pc(&s.dir))) && !searching();
                    let sorted = if h == recycle::list_window() { Some(recycle::sort_order()) }
                        else { (!drives).then(|| (SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed))) };
                    let direction = sorted.filter(|&(col, _)| col == i).map(|(_, asc)| asc);
                    let sorted = direction.is_some();
                    let arrow = match direction { None => "", Some(true) => "  \u{2191}", Some(false) => "  \u{2193}" };
                    let f = if look::COMPACT { list_fonts().1 as HFONT }
                        else { font(13, if sorted { 600 } else { 400 }, ui_face()) as HFONT };
                    let of = SelectObject(dc, f);
                    SetBkMode(dc, TRANSPARENT as i32);
                    let ink = if look::COMPACT { look::roles().heading } else if sorted { pal().text } else { pal().dim };
                    text(dc, &format!("{}{arrow}", wstr(buf.as_ptr())), rc(r.left + sc(look::CELL_PAD), r.top, r.right - sc(8), r.bottom), ink, DT_LEFT);
                    SelectObject(dc, of);
                    if !look::COMPACT { DeleteObject(f); }
                    CDRF_SKIPDEFAULT as isize
                }
                _ => 0,
            };
        }
    }
    // A buffered list/header repaint can blit across the overlaid cascade.
    // Restore only the damaged strip, including after a Name header hover.
    let mut dirty = RECT::default();
    let overlay = if m == WM_PAINT && crate::menus::quicknav::enabled() && GetUpdateRect(h,&mut dirty,0)!=0 {
        GetDlgItem(h,crate::menus::quicknav::ID)
    } else { ptr::null_mut() };
    let result = DefSubclassProc(h, m, wp, lp);
    // Resizing can reset Small icons spacing. Restore it outside the paint cycle.
    if grouped && m == WM_SIZE && viewmode::small() { crate::listing::small_columns(h); }
    if !overlay.is_null() && IsWindow(overlay)!=0 {
        MapWindowPoints(h,overlay,(&mut dirty as *mut RECT).cast(),2);
        if dirty.right>0 { InvalidateRect(overlay,&dirty,0); }
    }
    if matches!(m, WM_NCPAINT | WM_PAINT | WM_PRINT | WM_VSCROLL | WM_HSCROLL | WM_MOUSEWHEEL
        | WM_MOUSEHWHEEL | WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCLBUTTONDOWN | WM_CAPTURECHANGED
        | WM_SIZE | WM_KEYDOWN | LVM_SCROLL | LVM_ENSUREVISIBLE) {
        super::scrollbar::repaint(h, m, wp);
    }
    result
}
