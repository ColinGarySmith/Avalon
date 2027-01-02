#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetCapture, ReleaseCapture, SetFocus};
use winrust_common::style::phosphor::{get, NAMES};

const WIDTH: i32 = 276;
const SLIDER: i32 = 222;
const HEIGHT: i32 = 262;
const PAD: i32 = 16;
thread_local! {
    static OWNER: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static DRAG: Cell<Option<u8>> = const { Cell::new(None) };
}

pub(super) fn label() -> &'static str { t!("Оттенок значков", "Icon tint", tw: "圖示色調") }

pub(super) unsafe fn open(owner: HWND, anchor: RECT) {
    let mut point = POINT { x: anchor.right, y: anchor.top };
    ClientToScreen(owner, &mut point);
    let mut monitor: MONITORINFO = std::mem::zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0 { return; }
    let work = monitor.rcWork;
    let x = (point.x - sc(WIDTH)).min(work.right - sc(WIDTH)).max(work.left);
    let y = (point.y - sc(HEIGHT)).min(work.bottom - sc(HEIGHT)).max(work.top);
    let name = w("RustExplorerPalette");
    let inst = GetModuleHandleW(ptr::null());
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: name.as_ptr(),
        hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed()
    });
    OWNER.set(owner);
    let h = CreateWindowExW(WS_EX_TOOLWINDOW, name.as_ptr(), w(label()).as_ptr(), WS_POPUP,
        x, y, sc(WIDTH), sc(HEIGHT), GetAncestor(owner, GA_ROOT), ptr::null_mut(), inst, ptr::null());
    if !h.is_null() {
        ShowWindow(h, SW_SHOW);
        SetFocus(h);
    }
}

unsafe fn paint(h: HWND) {
    let mut ps = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let p = pal();
    fill(dc, rc(0, 0, sc(WIDTH), sc(HEIGHT)), p.line, 0);
    fill(dc, rc(1, 1, sc(WIDTH)-1, sc(HEIGHT)-1), look::roles().title, 0);
    let f = font(look::FONT, 400, ui_face()) as HFONT;
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    let row = |y| rc(sc(PAD), sc(y), sc(WIDTH-PAD), sc(y+24));
    let (selected, _) = preferences::colours();
    for (i, name) in NAMES.iter().enumerate() {
        let y = 6 + 24 * i as i32;
        if i == selected { fill(dc, rc(sc(6), sc(y), sc(WIDTH-6), sc(y+24)), p.active, 0); }
        text(dc, name, row(y), p.text, DT_LEFT);
        let roles = get((i, 100));
        for (j, colour) in [roles.folder, roles.palette.text, roles.palette.dim].into_iter().enumerate() {
            let x = WIDTH - PAD - 14 * (3 - j as i32);
            fill(dc, rc(sc(x), sc(y+6), sc(x+12), sc(y+18)), colour, 0);
        }
    }
    fill(dc, rc(sc(PAD), sc(154), sc(WIDTH-PAD), sc(154)+1), p.line, 0);
    text(dc, t!("Яркость", "Intensity", tw: "強度"), row(158), p.dim, DT_LEFT);
    for (i, value) in ["−10", "−1", "100%", "+1", "+10"].iter().enumerate() {
        let x = 91 + i as i32 * 34;
        text(dc, value, rc(sc(x), sc(158), sc(x+34), sc(182)), p.text, DT_CENTER);
    }
    let amount = preferences::strength();
    text(dc, label(), row(185), p.text, DT_LEFT);
    text(dc, &format!("{amount}%"), row(185), p.text, DT_RIGHT);
    let x = sc(PAD) + (sc(WIDTH-2*PAD) * i32::from(amount) + 50) / 100;
    fill(dc, rc(sc(PAD), sc(SLIDER-2), sc(WIDTH-PAD), sc(SLIDER+2)), p.line, 0);
    fill(dc, rc(sc(PAD), sc(SLIDER-2), x, sc(SLIDER+2)), p.dim, 0);
    fill(dc, rc(x-sc(4), sc(SLIDER-7), x+sc(4), sc(SLIDER+7)), p.text, 0);
    text(dc, "0%", row(233), p.dim, DT_LEFT);
    text(dc, "50%", row(233), p.dim, DT_CENTER);
    text(dc, "100%", row(233), p.dim, DT_RIGHT);
    SelectObject(dc, old);
    DeleteObject(f);
    EndPaint(h, &ps);
}

unsafe fn preview(h: HWND, value: u8) {
    if value == preferences::strength() { return; }
    preferences::preview(value);
    let (list, group) = ST.with_borrow(|s| (s.main_list, s.glist));
    for window in [list, group, nav_window() as HWND, h] {
        if !window.is_null() { InvalidateRect(window, ptr::null(), 0); }
    }
}

unsafe fn commit() {
    if DRAG.take().is_some_and(|old| old != preferences::strength()) {
        preferences::save_strength();
        crate::panes::update_other_theme();
    }
}

unsafe fn slide(h: HWND, x: i32) {
    let length = sc(WIDTH - 2 * PAD).max(1);
    preview(h, (((x - sc(PAD)) * 100 + length / 2) / length).clamp(0, 100) as u8);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let x = lp as i16 as i32;
    let y = (lp >> 16) as i16 as i32;
    match m {
        WM_PAINT => paint(h),
        WM_ACTIVATE if wp & 65535 == 0 => { commit(); DestroyWindow(h); }
        WM_LBUTTONDOWN => {
            let command = if (sc(6)..sc(150)).contains(&y) {
                Some(((y-sc(6)) * 6 / (sc(150)-sc(6))) as usize)
            } else if (sc(158)..sc(182)).contains(&y) && (sc(91)..sc(261)).contains(&x) {
                Some(6 + ((x-sc(91))*5/(sc(261)-sc(91))) as usize)
            } else { None };
            if let Some(id) = command {
                look::apply_theme(OWNER.get(), look::THEME + id);
                InvalidateRect(h, ptr::null(), 0);
            } else if (sc(209)..sc(233)).contains(&y) {
                DRAG.set(Some(preferences::strength()));
                SetCapture(h);
                slide(h, x);
            } else if y >= sc(233) {
                DRAG.set(Some(preferences::strength()));
                preview(h, if x < sc(80) { 0 } else if x > sc(WIDTH-80) { 100 } else { 50 });
                commit();
            }
        }
        WM_MOUSEMOVE if DRAG.get().is_some() => slide(h, x),
        WM_LBUTTONUP if DRAG.get().is_some() => { slide(h, x); commit(); ReleaseCapture(); }
        WM_CAPTURECHANGED | WM_DESTROY => commit(),
        WM_KEYDOWN => match wp {
            27 | 13 => { DestroyWindow(h); }
            37 | 39 | 36 | 35 => {
                let current = preferences::strength();
                DRAG.set(Some(current));
                preview(h, match wp { 36 => 0, 35 => 100, 37 => current.saturating_sub(1), _ => (current + 1).min(100) });
                commit();
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
