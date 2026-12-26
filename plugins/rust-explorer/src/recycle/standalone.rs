//! Only the standalone bin needs a second edit control. The embedded bin
//! gets input from the same address bar as all other folders.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::paint::rc;
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*}};

/// The legacy standalone window has no address bar.
pub(super) unsafe fn paint_search(dc: HDC, sr: RECT, glyph_font: HFONT) {
    let pal = crate::ui::pal();
    if GetFocus() == EDIT.get() { crate::ui::fill(dc, sr, pal.accent, crate::ui::sc(12)); }
    crate::ui::fill(dc, rc(sr.left + 2, sr.top + 2, sr.right - 2, sr.bottom - 2), crate::ui::pill(), crate::ui::sc(10));
    SelectObject(dc, glyph_font as _);
    crate::ui::text(dc, "\u{E721}", rc(sr.left + crate::ui::sc(14), sr.top, sr.left + crate::ui::sc(34), sr.bottom), pal.dim, DT_LEFT);
}

/// The search pill, top right.
pub(super) unsafe fn search_rect(h: HWND) -> RECT {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    if crate::ui::look::COMPACT {
        let right = cr.right - crate::ui::sc(12);
        return rc((cr.right / 2).max(right - crate::ui::sc(340)), crate::ui::sc(9), right, crate::ui::sc(37));
    }
    let right = cr.right - crate::ui::sc(20);
    rc((right - crate::ui::sc(360)).max(crate::ui::sc(300)).min(right - crate::ui::sc(60)), crate::ui::sc(28), right, crate::ui::sc(64))
}
