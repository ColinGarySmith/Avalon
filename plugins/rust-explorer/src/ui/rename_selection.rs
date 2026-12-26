//! The standard EDIT draws selected text with COLOR_HIGHLIGHT, ignoring
//! WM_CTLCOLOREDIT. Use its own glyph layout, including IME and horizontal
//! scrolling, then remap the selected span in a small offscreen buffer.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

fn dib(color: u32) -> u32 { (color & 255) << 16 | (color & 0xff00) | (color >> 16 & 255) }

fn recolour(row: &mut [u32], background: u32, foreground: u32, theme_bg: u32, theme_fg: u32) {
    // The endpoints are system highlight pixels. Use the channel with
    // the most contrast to recover the coverage of antialiased glyphs.
    let shift = [0u32, 8, 16].into_iter()
        .max_by_key(|&s| ((foreground >> s) & 255).abs_diff((background >> s) & 255)).unwrap_or(0);
    let channel = |c: u32| ((c >> shift) & 255) as i32;
    let delta = channel(foreground) - channel(background);
    for pixel in row {
        let alpha = if delta == 0 { 0 } else { ((channel(*pixel) - channel(background)) * 255 / delta).clamp(0, 255) };
        *pixel = mix(theme_bg, theme_fg, alpha as f32 / 255.0);
    }
}

unsafe fn selected_text(edit: HWND, dc: HDC, width: i32, height: i32) -> bool {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = ptr::null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if bitmap.is_null() { return false; }
    let mem = CreateCompatibleDC(dc);
    if mem.is_null() { DeleteObject(bitmap); return false; }
    let old = SelectObject(mem, bitmap);
    fill(mem, rc(0, 0, width, height), pill(), 0);
    SendMessageW(edit, WM_PRINTCLIENT, mem as usize, PRF_CLIENT as isize);
    GdiFlush();
    let data = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
    let highlight = dib(GetSysColor(COLOR_HIGHLIGHT));
    let ink = dib(GetSysColor(COLOR_HIGHLIGHTTEXT));
    let p = pal();
    let bg = dib(mix(p.bg, p.text, 0.28));
    let fg = dib(p.text);
    // Find both edges across the entire line so a glyph touching an edge
    // does not leave a stripe of the Windows selection colour.
    let mut start = width as usize;
    let mut end = 0;
    for row in data.chunks_exact(width as usize) {
        let selected = |v: &u32| v & 0xff_ffff == highlight;
        if let Some(first) = row.iter().position(selected) {
            start = start.min(first);
            end = end.max(row.iter().rposition(selected).unwrap_or(first) + 1);
        }
    }
    if start < end {
        for row in data.chunks_exact_mut(width as usize) {
            recolour(&mut row[start..end], highlight, ink, bg, fg);
        }
    }
    BitBlt(dc, 0, 0, width, height, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteDC(mem);
    DeleteObject(bitmap);
    true
}

// A themed EDIT's native cue banner ignores WM_CTLCOLOREDIT. Draw the
// placeholder with the same palette and background as the surrounding field.
pub(crate) unsafe fn paint_hint(edit: HWND, hint: &str) {
    let mut ps = std::mem::zeroed();
    let dc = BeginPaint(edit, &mut ps);
    let mut bounds = std::mem::zeroed();
    GetClientRect(edit, &mut bounds);
    fill(dc, bounds, pill(), 0);
    let old = SelectObject(dc, SendMessageW(edit, WM_GETFONT, 0, 0) as HFONT);
    SetBkMode(dc, TRANSPARENT as i32);
    text(dc, hint, bounds, pal().dim, DT_LEFT);
    SelectObject(dc, old);
    EndPaint(edit, &ps);
}

pub(crate) unsafe fn paint_selection(edit: HWND) -> bool {
    look::COMPACT && EDIT_ROW.get() >= 0 && paint_edit_selection(edit)
}

pub(crate) fn selection_changed(m: u32, wp: WPARAM) -> bool {
    matches!(m, EM_SETSEL | WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK)
        || (m == WM_MOUSEMOVE && wp & 1 != 0)
}

pub(crate) unsafe fn paint_edit_selection(edit: HWND) -> bool {
    if GetFocus() != edit { return false; }
    let mut a = 0u32;
    let mut b = 0u32;
    SendMessageW(edit, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
    if a == b { return false; }
    let mut bounds = std::mem::zeroed();
    GetClientRect(edit, &mut bounds);
    if bounds.right <= 0 || bounds.bottom <= 0 { return false; }
    if bounds.right.checked_mul(bounds.bottom).is_none() { return false; }
    let mut ps = std::mem::zeroed();
    let dc = BeginPaint(edit, &mut ps);
    if !selected_text(edit, dc, bounds.right, bounds.bottom) {
        SendMessageW(edit, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
    }
    EndPaint(edit, &ps);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn theme_tracks_glyph_contrast_in_both_directions() {
        for (bg, fg) in [(0x0078d7, 0xffffff), (0xffff00, 0), (0x0000ff, 0xffffff)] {
            let mut pixels = [bg, fg];
            super::recolour(&mut pixels, bg, fg, 0x102030, 0xe8cf96);
            assert_eq!(pixels, [0x102030, 0xe8cf96]);
        }
    }
}
