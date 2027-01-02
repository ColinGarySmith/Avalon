use std::ptr;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
};

/// Fills the rectangle in colour `c`, excluding the right and bottom edges.
/// A positive diameter `rad` rounds the corners with antialiasing.
///
/// # Safety
/// `dc` must be a valid device context.
pub unsafe fn fill_rect(dc: HDC, r: RECT, c: u32, rad: i32) {
    unsafe {
        let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        if wd <= 0.0 || ht <= 0.0 { return; }
        let mut g: *mut GpGraphics = ptr::null_mut();
        if rad <= 0 || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            let b = CreateSolidBrush(c);
            if rad <= 0 {
                FillRect(dc, &r, b);
            } else {
                let (ob, op) = (SelectObject(dc, b), SelectObject(dc, GetStockObject(NULL_PEN)));
                RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
                SelectObject(dc, ob);
                SelectObject(dc, op);
            }
            DeleteObject(b);
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // pixel i spans [i, i+1): straight edges stay crisp
        let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(wd).min(ht));
        let mut path: *mut GpPath = ptr::null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut br: *mut GpSolidFill = ptr::null_mut();
        GdipCreateSolidFill(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), &mut br); // COLORREF -> ARGB
        GdipFillPath(g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
    }
}
