//! Paint only the non-client scrollbar strips. Windows owns range, capture,
//! thumb tracking, line/page scrolling and accessibility.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Controls::STATE_SYSTEM_INVISIBLE;

// The native tracking loop draws the thumb again after WM_VSCROLL returns.
pub(super) const AFTER_TRACK: u32 = WM_APP + 0x615;

unsafe fn bar(h: HWND, dc: HDC, window: RECT, vertical: bool) {
    let mut info: SCROLLBARINFO = std::mem::zeroed();
    info.cbSize = size_of::<SCROLLBARINFO>() as u32;
    let object = if vertical { OBJID_VSCROLL } else { OBJID_HSCROLL };
    if GetScrollBarInfo(h, object, &mut info) == 0 || info.rgstate[0] & STATE_SYSTEM_INVISIBLE != 0 { return; }
    let mut r = info.rcScrollBar;
    OffsetRect(&mut r, -window.left, -window.top);
    let (length, width) = (r.bottom - r.top, r.right - r.left);
    let (length, width) = if vertical { (length, width) } else { (width, length) };
    if width <= 0 || length <= 0 { return; }
    let area = |a, b, start, end| {
        if vertical { rc(r.left + a, r.top + start, r.left + b, r.top + end) }
        else { rc(r.left + start, r.top + a, r.left + end, r.top + b) }
    };
    let p = pal();
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    let paint = |rect: RECT, color| {
        SetDCBrushColor(dc, color);
        FillRect(dc, &rect, brush);
    };
    let pressed = |part: usize| info.rgstate[part] & 0x8 != 0; // STATE_SYSTEM_PRESSED
    let track = look::roles().status;
    paint(r, track);
    let arrow = info.dxyLineButton.clamp(0, length / 2);
    let start = info.xyThumbTop.max(arrow);
    let end = info.xyThumbBottom.min(length - arrow);
    // MSAA reports the native thumb's coordinates relative to the bar.
    if end > start {
        let pad = (width / 5).max(1);
        let ink = if pressed(3) { p.text } else { mix(track, p.text, 0.54) };
        paint(area(pad, width - pad, start, end), ink);
    }
    let span = (width.min(arrow) / 5).max(0);
    for (idx, middle, direction) in [(1, arrow/2, 1), (5, length-1-arrow/2, -1)] {
        let ink = if pressed(idx) { p.text } else { p.dim };
        for i in 0..=span {
            let y = middle + direction * (i - span/2);
            paint(area(width/2-i, width/2-i+1, y, y+1), ink);
            paint(area(width/2+i, width/2+i+1, y, y+1), ink);
        }
    }
}

pub(super) unsafe fn repaint(h: HWND, msg: u32, wp: WPARAM) {
    if !look::COMPACT || desk() { return; }
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & (WS_VSCROLL | WS_HSCROLL) == 0 { return; }
    let mut bounds: RECT = std::mem::zeroed();
    if GetWindowRect(h, &mut bounds) == 0 { return; }
    let printing = msg == WM_PRINT;
    let dc = if printing { wp as HDC } else { GetWindowDC(h) };
    if dc.is_null() { return; }
    if style & WS_VSCROLL != 0 { bar(h, dc, bounds, true); }
    if style & WS_HSCROLL != 0 { bar(h, dc, bounds, false); }
    if !printing { ReleaseDC(h, dc); }
}
