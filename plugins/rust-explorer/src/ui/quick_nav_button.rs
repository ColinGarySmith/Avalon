use super::*;

pub(super) unsafe fn paint(dc: HDC, r: RECT, hot: i32) {
    let enabled = !disabled(QUICK_NAV);
    let active = enabled && menus::quicknav::enabled();
    let bg = if enabled && hot == QUICK_NAV { pal().hover }
        else if active { pal().active } else { pal().bg };
    let ink = if active { pal().accent } else if enabled { pal().text } else { off() };
    unsafe { fill(dc, r, bg, 0); }
    let x = (r.left + r.right - sc(10)) / 2;
    let y = (r.top + r.bottom - sc(12)) / 2;
    for i in 0..3 {
        let left = x + sc(i * 4);
        unsafe { fill(dc, rc(left, y + sc(i * 2), left + sc(2), y + sc(10 + i)), ink, 0); }
    }
}
