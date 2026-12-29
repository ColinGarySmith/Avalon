#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::path::Path;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};

// ---------- layout and hit testing ----------

pub(crate) struct Layout { pub(crate) tabs: Vec<RECT>, pub(crate) close: Vec<RECT>, pub(crate) plus: RECT, pub(crate) back: RECT, pub(crate) fwd: RECT, pub(crate) up: RECT, pub(crate) reload: RECT, pub(crate) new: RECT, pub(crate) pill: RECT, pub(crate) search: RECT, pub(crate) view: RECT, pub(crate) quick_nav: RECT, pub(crate) dual: RECT, pub(crate) side: RECT, pub(crate) more: RECT, pub(crate) command_ids: toolbar::Toolbar, pub(crate) bin: Vec<RECT>, pub(crate) cmds: Vec<RECT> }

pub(crate) fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }

/// Width of the New button: glyph, the translated label and the drop-down chevron at the window DPI.
pub(crate) fn new_button_w() -> i32 {
    NEW_W.with(|c| {
        if c.get() > 0 { return c.get(); }
        let text_w = unsafe {
            let dc = GetDC(ptr::null_mut());
            let f = font(13, 400, ui_face()) as HFONT;
            let old = SelectObject(dc, f);
            let label = w(new_label());
            let mut sz: SIZE = std::mem::zeroed();
            GetTextExtentPoint32W(dc, label.as_ptr(), label.len() as i32 - 1, &mut sz);
            SelectObject(dc, old);
            DeleteObject(f);
            ReleaseDC(ptr::null_mut(), dc);
            sz.cx
        };
        let width = (text_w + sc(54)).max(sc(74));
        c.set(width);
        width
    })
}

pub(crate) fn layout(cw: i32, n: usize) -> Layout {
    layout_with_toolbar(cw, n, preferences::toolbar())
}

pub(super) fn layout_with_toolbar(cw: i32, n: usize, command_ids: toolbar::Toolbar) -> Layout {
    let (ty0, ty1) = if look::COMPACT { (sc(3), sc(25)) } else { (sc(8), sc(36)) };
    let reserve = if crate::progress::active() { sc(130) } else { 0 };
    let min_tab = if reserve > 0 { sc(48) } else { sc(90) };
    let tw = ((cw - reserve - sc(12) * 2 - sc(36)) / n.max(1) as i32 - sc(4)).clamp(min_tab, sc(220));
    let tabs: Vec<RECT> = (0..n as i32).map(|i| { let l = sc(12) + i * (tw + sc(4)); rc(l, ty0, l + tw, ty1) }).collect();
    let close = tabs.iter().map(|t| rc(t.right - sc(26), (t.top + t.bottom) / 2 - sc(10), t.right - sc(6), (t.top + t.bottom) / 2 + sc(10))).collect();
    let px = tabs.last().map_or(sc(12), |t| t.right + sc(4));
    let plus = rc(px, ty0 + sc(2), px + sc(26), ty1 - sc(2));
    let (by0, by1, bs) = if look::COMPACT { (sc(29), sc(56), sc(27)) } else { (sc(44), sc(80), sc(36)) };
    let recycle = crate::recycle::visible();
    let show_quick_nav = look::COMPACT && !recycle;
    // At the splitter minimum, preserve an editable address without dropping navigation.
    let (pad, gap, bs) = if cw < sc(445) && show_quick_nav { (sc(4), 0, sc(20)) }
        else if cw < sc(445) { (sc(6), 0, sc(22)) } else { (sc(12), sc(4), bs) };
    let btn = |i: i32| rc(pad + i * (bs + gap), by0, pad + i * (bs + gap) + bs, by1);
    let more = rc(cw - pad - bs, by0, cw - pad, by1);
    let before = |r: RECT| rc(r.left - gap - bs, by0, r.left - gap, by1);
    let side = before(more);
    let dual = before(side);
    let view = before(dual);
    let search = before(view);
    let reload = btn(3);
    let quick_nav = if show_quick_nav { btn(4) } else { RECT::default() };
    let navigation_end = reload.right.max(quick_nav.right);
    let (can_new, drives) = ST.with(|s| s.try_borrow().map_or((false, false), |s| (can_create(&s.dir), this_pc(&s.dir))));
    let show_new = can_new && !recycle && search.left - navigation_end >= new_button_w() + sc(138);
    let new = if show_new { let l = navigation_end + sc(6); rc(l, by0, l + new_button_w(), by1) } else { rc(0, 0, 0, 0) };
    let start = if show_new { new.right } else { navigation_end } + sc(8);
    // command buttons only while the address pill keeps a usable width
    let cmds: Vec<RECT> = if cw >= sc(900) && !drives && !recycle {
        (0..(command_ids.visible().len() as i32).min(if cw >= sc(980) { 7 } else { 5 })).map(|i| { let l = start + i * (bs + sc(4)); rc(l, by0, l + bs, by1) }).collect()
    } else { vec![] };
    // Reserve search space. More carries all commands on narrow panes.
    let mut bin = Vec::new();
    let mut left = cmds.last().map_or(start, |r| r.right + sc(8));
    if recycle {
        let widths = if look::COMPACT { [bs; 4] } else { [72, 132, 74, 114].map(sc) };
        let reserve = sc(if look::COMPACT { 110 } else { 170 });
        for width in widths {
            let right = left + width;
            if right + reserve > search.left { break; }
            bin.push(rc(left, by0, right, by1));
            left = right + gap;
        }
    }
    let pill = rc(left, by0, search.left - sc(8), by1);
    Layout { tabs, close, plus, back: btn(0), fwd: btn(1), up: btn(2), reload, new, pill, search, view, quick_nav, dual, side, more, command_ids, bin, cmds }
}

pub(crate) fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// The tab under (x, y), the chrome's client coordinates: files dragged over the tabs go there.
pub unsafe fn tab_at(chrome: HWND, x: i32, y: i32) -> Option<usize> {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(chrome, &mut r);
    let n = ST.with(|c| c.try_borrow().map_or(1, |s| s.tabs.len()));
    layout(r.right, n).tabs.iter().position(|t| inside(t, x, y))
}

/// The gap between the tabs (0..=len) nearest to client x: where a dragged tab lands.
pub(crate) fn tab_gap(tabs: &[RECT], x: i32) -> usize {
    tabs.iter().position(|t| x < (t.left + t.right) / 2).unwrap_or(tabs.len())
}

/// The other explorer window under the screen point `sp` (None: empty desktop, another app, or this same window).
pub(crate) unsafe fn other_explorer_at(sp: POINT, own: HWND) -> HWND {
    let hit = WindowFromPoint(sp);
    if hit.is_null() { return ptr::null_mut(); }
    let root = GetAncestor(hit, GA_ROOT);
    if root.is_null() || root == own { return ptr::null_mut(); }
    let mut cls = [0u16; 32];
    let n = GetClassNameW(root, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    if String::from_utf16_lossy(&cls[..n.min(cls.len())]) == "RustExplorer" { root } else { ptr::null_mut() }
}

/// Tells another explorer window that a dragged tab is over it at screen point `sp`; Some(slot) = it accepted the drop.
pub(crate) unsafe fn send_tab_hover(target: HWND, sp: POINT) -> Option<usize> {
    if target.is_null() { return None; }
    let mut res = 0usize;
    let ok = SendMessageTimeoutW(target, WM_TAB_DRAG, sp.x as isize as usize, sp.y as isize, SMTO_ABORTIFHUNG, 500, &mut res) != 0 && res > 0;
    ok.then(|| res - 1)
}

pub(crate) unsafe fn send_tab_leave(target: HWND) {
    if target.is_null() { return; }
    let mut res = 0usize;
    let _ = SendMessageTimeoutW(target, WM_TAB_DRAG_LEAVE, 0, 0, SMTO_ABORTIFHUNG, 300, &mut res);
}

/// Hands `dir` to the other window `target`, to become its tab at `slot`; true when it took it.
pub(crate) unsafe fn send_tab_move(target: HWND, slot: usize, dir: &Path) -> bool {
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    let text = format!("{slot}\0{}", dir.to_string_lossy());
    let wide: Vec<u16> = text.encode_utf16().collect();
    let c = COPYDATASTRUCT { dwData: TAB_MOVE_MAGIC, cbData: (wide.len() * 2) as u32, lpData: wide.as_ptr() as *mut _ };
    let mut res = 0usize;
    SendMessageTimeoutW(target, WM_COPYDATA, 0, &c as *const _ as isize, SMTO_ABORTIFHUNG, 3000, &mut res) != 0 && res == 1
}

/// Hover of a dragged tab from another explorer window: marks the gap in this window's tab bar (or the end when over the
/// list). Returns the insert slot, or None when the point is outside this window.
pub unsafe fn remote_tab_drag(h: HWND, sx: i32, sy: i32) -> Option<usize> {
    let (chrome, n) = ST.with_borrow(|st| (st.tab, st.tabs.len()));
    if chrome.is_null() { return None; }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut wr);
    if sx < wr.left || sx >= wr.right || sy < wr.top || sy >= wr.bottom {
        clear_remote_tab_drag(h);
        return None;
    }
    let mut p = POINT { x: sx, y: sy };
    ScreenToClient(chrome, &mut p);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(chrome, &mut cr);
    let slot = if p.y >= 0 && p.y < sc(40) { tab_gap(&layout(cr.right, n).tabs, p.x) } else { n };
    if REMOTE_HOVER.replace(Some(slot)) != Some(slot) { InvalidateRect(chrome, ptr::null(), 0); }
    Some(slot)
}

pub unsafe fn clear_remote_tab_drag(_h: HWND) {
    if REMOTE_HOVER.replace(None).is_some() {
        let chrome = ST.with_borrow(|st| st.tab);
        if !chrome.is_null() { InvalidateRect(chrome, ptr::null(), 0); }
    }
}

pub(crate) const BIN_ACTION: i32 = 40;

pub(crate) fn disabled(key: i32) -> bool {
    if key == QUICK_NAV { return !crate::viewmode::quick_nav_available(); }
    if (BIN_ACTION..BIN_ACTION + 4).contains(&key) { return !crate::recycle::bar_enabled((key - BIN_ACTION) as usize); }
    crate::recycle::visible() && (matches!(key, NEW | SIDE | SCOPE) || (CMD..CMD_END).contains(&key))
}

pub(crate) fn hit(l: &Layout, x: i32, y: i32) -> i32 {
    for (i, c) in l.close.iter().enumerate() { if inside(c, x, y) && (l.tabs.len() > 1 || crate::panes::embedded()) { return CLOSE + i as i32; } }
    for (i, t) in l.tabs.iter().enumerate() { if inside(t, x, y) { return TAB + i as i32; } }
    for (k, r) in [(BACK, &l.back), (FWD, &l.fwd), (UP, &l.up), (RELOAD, &l.reload), (NEW, &l.new), (SEARCH, &l.search), (VIEW, &l.view), (QUICK_NAV, &l.quick_nav), (DUAL, &l.dual), (SIDE, &l.side), (MORE, &l.more), (PLUS, &l.plus)] {
        if inside(r, x, y) { return k; }
    }
    if let Some(i) = l.bin.iter().position(|r| inside(r, x, y)) { return BIN_ACTION + i as i32; }
    for (&id, r) in l.command_ids.visible().iter().zip(&l.cmds) {
        if inside(r, x, y) { return CMD + id as i32; }
    }
    let sr = SCOPE_RECT.get();
    if (asking() || searching()) && !disabled(SCOPE) && sr.right > sr.left && inside(&sr, x, y) { return SCOPE; }
    NONE
}

/// Screen point under the New button: where its drop-down opens.
pub fn new_menu_anchor() -> Option<POINT> {
    let (chrome, n) = ST.with_borrow(|st| (st.tab, st.tabs.len()));
    if chrome.is_null() { return None; }
    unsafe {
        let mut wr: RECT = std::mem::zeroed();
        let mut cr: RECT = std::mem::zeroed();
        GetWindowRect(chrome, &mut wr);
        GetClientRect(chrome, &mut cr);
        let l = layout(cr.right, n);
        (l.new.right > l.new.left).then(|| POINT { x: wr.left + l.new.left, y: wr.bottom + sc(2) })
    }
}

/// Where the View button's menu opens.
pub fn view_menu_anchor() -> Option<POINT> {
    let (chrome, n) = ST.with_borrow(|st| (st.tab, st.tabs.len()));
    if chrome.is_null() { return None; }
    unsafe {
        let (mut wr, mut cr): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        GetWindowRect(chrome, &mut wr);
        GetClientRect(chrome, &mut cr);
        let v = layout(cr.right, n).view;
        (v.right > v.left).then(|| POINT { x: wr.left + v.left, y: wr.bottom + sc(2) })
    }
}

/// Puts the address box inside the pill.
pub fn place_edit(chrome: HWND) {
    unsafe {
        let Some((edit, dir)) = ST.with(|c| c.try_borrow().ok().map(|s| (s.edit, s.dir.clone()))) else { return };
        if edit.is_null() { return; }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(chrome, &mut r);
        let p = layout(r.right, 1).pill;
        let mut metrics: TEXTMETRICW = std::mem::zeroed();
        let dc = GetDC(edit);
        let old = SelectObject(dc, SendMessageW(edit, WM_GETFONT, 0, 0) as HFONT);
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(edit, dc);
        let eh = if look::COMPACT && metrics.tmHeight > 0 { metrics.tmHeight } else { sc(20) };
        let right_pad = scope_chip_metrics(chrome, &dir, p.right - p.left).map_or(sc(16), |(_, w)| w + sc(16));
        let inset = if look::COMPACT { sc(48) } else { sc(40) };
        MoveWindow(edit, p.left + inset, (p.top + p.bottom - eh) / 2, (p.right - p.left - inset - right_pad).max(0), eh, 1);
        if GetFocus() != edit { ShowWindow(edit, SW_HIDE); } // the path parts are painted instead until the pill is clicked
    }
}
