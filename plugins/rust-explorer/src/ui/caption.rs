//! Compact, owner-painted non-client caption. Windows still manages moving,
//! resizing, snapping, the system menu and all three system commands.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE, TME_NONCLIENT};

thread_local! {
    static HOT_BUTTON: Cell<u32> = const { Cell::new(0) };
    static DOWN_BUTTON: Cell<u32> = const { Cell::new(0) };
}

fn button_at(x: i32, y: i32, bounds: RECT, button: i32) -> u32 {
    if x < bounds.left || x >= bounds.right || y < bounds.top || y >= bounds.bottom { return HTNOWHERE; }
    match (bounds.right - 1 - x) / button.max(1) {
        0 => HTCLOSE,
        1 => HTMAXBUTTON,
        2 => HTMINBUTTON,
        _ if x < bounds.left + sc(26) => HTSYSMENU,
        _ => HTCAPTION,
    }
}

unsafe fn band(hwnd: HWND) -> RECT {
    let mut wr: RECT = std::mem::zeroed();
    let mut origin: POINT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    ClientToScreen(hwnd, &mut origin);
    let inset = (origin.x - wr.left).max(0);
    rc(inset, inset, wr.right - wr.left - inset, origin.y - wr.top)
}

fn resize_part(x: i32, y: i32, width: i32, height: i32, edge: i32) -> u32 {
    if x < 0 || y < 0 || x >= width || y >= height { return HTNOWHERE; }
    let corner = 3 * edge;
    let left = x < edge;
    let right = x >= width - edge;
    let top = y < edge;
    let bottom = y >= height - edge;
    if (left && y < corner) || (top && x < corner) { HTTOPLEFT }
    else if (right && y < corner) || (top && x >= width - corner) { HTTOPRIGHT }
    else if (left && y >= height - corner) || (bottom && x < corner) { HTBOTTOMLEFT }
    else if (right && y >= height - corner) || (bottom && x >= width - corner) { HTBOTTOMRIGHT }
    else if left { HTLEFT }
    else if right { HTRIGHT }
    else if top { HTTOP }
    else if bottom { HTBOTTOM }
    else { HTNOWHERE }
}

unsafe extern "system" fn edge_proc(child: HWND, msg: u32, wp: usize, lp: isize, _: usize, owner: usize) -> isize {
    let result = DefSubclassProc(child, msg, wp, lp);
    if msg == WM_NCHITTEST && matches!(result as u32, HTCLIENT | HTVSCROLL | HTHSCROLL) {
        let h = owner as HWND;
        let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        if (HTLEFT..=HTBOTTOMRIGHT).contains(&hit(h, pt)) { return HTTRANSPARENT as isize; }
    }
    result
}

unsafe fn hit(hwnd: HWND, mut pt: POINT) -> u32 {
    let mut window: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut window);
    pt.x -= window.left;
    pt.y -= window.top;
    if IsZoomed(hwnd) == 0 {
        let zone = resize_part(pt.x, pt.y, window.right - window.left, window.bottom - window.top, sc(5));
        if zone != HTNOWHERE { return zone; }
    }
    button_at(pt.x, pt.y, band(hwnd), sc(46))
}

unsafe fn draw(hwnd: HWND) {
    if IsIconic(hwnd) != 0 { return; }
    let r = band(hwnd);
    if r.right <= r.left || r.bottom <= r.top { return; }
    let dc = GetWindowDC(hwnd);
    if dc.is_null() { return; }
    let p = pal();
    let bg = look::roles().title;
    // FrameRect draws a single physical pixel independent of the mouse target.
    let mut window: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut window);
    let width = window.right - window.left;
    let height = window.bottom - window.top;
    fill(dc, rc(0, 0, width, r.bottom), bg, 0);
    fill(dc, rc(0, r.bottom, r.left, height), bg, 0);
    fill(dc, rc(r.right, r.bottom, width, height), bg, 0);
    fill(dc, rc(r.left, height - r.left, r.right, height), bg, 0);
    let border = CreateSolidBrush(p.line);
    FrameRect(dc, &rc(0, 0, width, height), border);
    DeleteObject(border);
    let side = sc(14);
    draw_folder_glyph(dc, r.left + sc(7), (r.top + r.bottom - side) / 2, side, side);
    let font = font(look::FONT, 400, ui_face()) as HFONT;
    let old = SelectObject(dc, font);
    let mode = SetBkMode(dc, TRANSPARENT as i32);
    let step = sc(46);
    let mut buf = [0u16; 2048];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    text(dc, &String::from_utf16_lossy(&buf[..n]), rc(r.left + sc(28), r.top, r.right - 3 * step - sc(4), r.bottom), p.text, DT_LEFT);
    SetBkMode(dc, mode);
    SelectObject(dc, old);
    DeleteObject(font);
    let pen = CreatePen(PS_SOLID, 1, p.text);
    let prev = SelectObject(dc, pen);
    let line = |x, y, right, bottom| { MoveToEx(dc, x, y, ptr::null_mut()); LineTo(dc, right, bottom); };
    let mid = (r.top + r.bottom) / 2;
    for (i, id) in [HTCLOSE, HTMAXBUTTON, HTMINBUTTON].into_iter().enumerate() {
        let right = r.right - i as i32 * step;
        let cx = right - step / 2;
        if HOT_BUTTON.get() == id { fill(dc, rc(right - step, r.top, right, r.bottom), p.hover, 0); }
        match id {
            HTCLOSE => {
                let n = sc(4);
                line(cx - n, mid - n, cx + n + 1, mid + n + 1);
                line(cx - n, mid + n, cx + n + 1, mid - n - 1);
            }
            HTMAXBUTTON => {
                let n = sc(3);
                let shift = if IsZoomed(hwnd) != 0 { sc(1) } else { 0 };
                if shift != 0 {
                    line(cx - n + shift, mid - n - shift, cx + n + shift, mid - n - shift);
                    line(cx + n + shift, mid - n - shift, cx + n + shift, mid + n - shift);
                }
                let (x, y) = (cx - shift, mid + shift);
                line(x - n, y - n, x + n, y - n);
                line(x + n, y - n, x + n, y + n);
                line(x + n, y + n, x - n, y + n);
                line(x - n, y + n, x - n, y - n);
            }
            _ => line(cx - sc(4), mid, cx + sc(5), mid),
        }
    }
    SelectObject(dc, prev);
    DeleteObject(pen);
    fill(dc, rc(r.left, r.bottom - 1, r.right, r.bottom), p.line, 0);
    ReleaseDC(hwnd, dc);
}

pub(crate) unsafe fn caption_message(h: HWND, m: u32, wp: usize, lp: isize) -> Option<isize> {
    if !look::COMPACT || crate::panes::embedded() || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION { return None; }
    let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
    match m {
        WM_SIZE if wp != SIZE_MINIMIZED as usize => {
            // Classic frames can clip the outer pixels even with DWM corners disabled.
            let mut bounds: RECT = std::mem::zeroed();
            if GetWindowRect(h, &mut bounds) != 0 {
                let width = bounds.right - bounds.left;
                let height = bounds.bottom - bounds.top;
                let region = CreateRectRgn(0, 0, 0, 0);
                if !region.is_null() {
                    let mut current: RECT = std::mem::zeroed();
                    GetWindowRgn(h, region);
                    let simple = GetRgnBox(region, &mut current) == SIMPLEREGION;
                    let same = simple && current.left == 0 && current.top == 0 && current.right == width && current.bottom == height;
                    if same || SetRectRgn(region, 0, 0, width, height) == 0 || SetWindowRgn(h, region, 1) == 0 {
                        DeleteObject(region);
                    }
                }
            }
            return None;
        }
        WM_PARENTNOTIFY if wp as u16 == WM_CREATE as u16 => {
            // Child controls cover the inside of the thin outline. Let their outer
            // few pixels pass resize hits through to this frame.
            SetWindowSubclass(lp as HWND, Some(edge_proc), 0x5245, h as usize);
            return None;
        }
        WM_NCCALCSIZE if lp != 0 => {
            // RECT is also the first member of NCCALCSIZE_PARAMS. Keep the native
            // maximized insets so the client stays inside the monitor work area.
            let client = &mut *(lp as *mut RECT);
            let outer = *client;
            DefWindowProcW(h, m, wp, lp);
            let inset = if IsZoomed(h) != 0 { (client.left - outer.left).max(0) } else { 1 };
            client.left = (outer.left + inset).min(outer.right);
            client.right = (outer.right - inset).max(client.left);
            client.bottom = (outer.bottom - inset).max(outer.top);
            client.top = (outer.top + inset + sc(30)).min(client.bottom);
        }
        WM_NCHITTEST => {
            let part = hit(h, pt);
            if part != HTNOWHERE { return Some(part as isize); }
            return None;
        }
        WM_NCRBUTTONDOWN | WM_NCRBUTTONUP if matches!(wp as u32, HTCAPTION | HTSYSMENU) => {
            if m == WM_NCRBUTTONUP { caption_menu(h, pt); }
        }
        WM_NCPAINT => {
            draw(h);
        }
        WM_NCACTIVATE => {
            let result = DefWindowProcW(h, m, wp, -1);
            draw(h);
            return Some(result);
        }
        WM_SETTEXT => {
            let result = DefWindowProcW(h, m, wp, lp);
            draw(h);
            return Some(result);
        }
        WM_NCMOUSEMOVE => {
            if HOT_BUTTON.replace(wp as u32) != wp as u32 { draw(h); }
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut track);
        }
        0x02A2 => { HOT_BUTTON.set(0); draw(h); } // WM_NCMOUSELEAVE
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if matches!(wp as u32, HTCLOSE | HTMINBUTTON | HTMAXBUTTON) => {
            DOWN_BUTTON.set(wp as u32);
            SetCapture(h);
        }
        WM_LBUTTONUP if DOWN_BUTTON.get() != 0 => {
            let button = DOWN_BUTTON.replace(0);
            ReleaseCapture();
            let mut pos = pt;
            ClientToScreen(h, &mut pos);
            if hit(h, pos) == button {
                let command = match button {
                    HTCLOSE => SC_CLOSE,
                    HTMINBUTTON => SC_MINIMIZE,
                    _ if IsZoomed(h) != 0 => SC_RESTORE,
                    _ => SC_MAXIMIZE,
                };
                PostMessageW(h, WM_SYSCOMMAND, command as usize, 0);
            }
        }
        WM_CAPTURECHANGED => { DOWN_BUTTON.set(0); return None; }
        _ => return None,
    }
    Some(0)
}

unsafe fn caption_menu(h: HWND, pt: POINT) {
    let popup = CreatePopupMenu();
    let zoomed = IsZoomed(h) != 0;
    if zoomed { crate::menu::item(popup, SC_RESTORE as usize, "", t!("Восстановить", "Restore", tw: "還原"), false); }
    else {
        crate::menu::item(popup, SC_MOVE as usize, "", t!("Переместить", "Move", tw: "移動"), false);
        crate::menu::item(popup, SC_SIZE as usize, "", t!("Размер", "Size", tw: "大小"), false);
    }
    crate::menu::item(popup, SC_MINIMIZE as usize, "", t!("Свернуть", "Minimize", tw: "最小化"), false);
    if !zoomed { crate::menu::item(popup, SC_MAXIMIZE as usize, "", t!("Развернуть", "Maximize", tw: "最大化"), false); }
    crate::menu::sep(popup);
    crate::menu::item(popup, SC_CLOSE as usize, "", t!("Закрыть", "Close", tw: "關閉"), false);
    let id = crate::menu::track_at(h, popup, Some(pt));
    if id > 0 { PostMessageW(h, WM_SYSCOMMAND, id as usize, (pt.x as u16 as isize) | ((pt.y as u16 as isize) << 16)); }
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    #[test]
    fn resize_targets_extend_inside_the_outline() {
        let at = |x, y| resize_part(x, y, 900, 600, 5);
        assert_eq!(at(3, 200), HTLEFT);
        assert_eq!(at(896, 250), HTRIGHT);
        assert_eq!(at(10, 3), HTTOPLEFT);
        assert_eq!(at(898, 589), HTBOTTOMRIGHT);
        assert_eq!(at(450, 596), HTBOTTOM);
        assert_eq!(at(450, 4), HTTOP);
        assert_eq!(at(895, 200), HTRIGHT);
        assert_eq!(at(894, 200), HTNOWHERE);
        assert_eq!(at(-1, 20), HTNOWHERE);
    }
}
