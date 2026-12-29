#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};

// ---------- painting ----------

/// GDI+ for anti-aliased rounded shapes (started once in main); fill() falls back to plain GDI without it.
pub fn gdiplus_start() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    unsafe {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, ptr::null_mut());
    }
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
pub(crate) unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    let rad = if square() { 0 } else { rad };
    use windows_sys::Win32::Graphics::GdiPlus::*;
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

pub(crate) unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    SetTextColor(dc, c);
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}

/// A rounded highlight that eases in on hover and flashes in the accent colour on click; `base` is what it sits on.
pub(crate) unsafe fn glow(dc: HDC, key: i32, r: RECT, base: u32, to: u32, rad: i32, on: bool) {
    let (t, p) = (hv(key, on), press_t(key));
    if t > 0.01 || p > 0.0 { fill(dc, r, mix(mix(base, to, t), pal().accent, 0.45 * p), rad); }
}

pub(crate) unsafe fn paint_chrome(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    // everything painting needs from the window state, copied out so nothing is borrowed while drawing
    let snap = ST.with(|c| c.try_borrow().ok().map(|s| (s.tabs.iter().map(|t| label(&t.dir)).collect::<Vec<_>>(), s.active, s.tabs.get(s.active).is_some_and(|t| t.trail.pos > 0), s.tabs.get(s.active).is_some_and(|t| t.trail.pos + 1 < t.trail.v.len()), s.thumbs, s.edit, s.dir.clone())));
    let Some((labels, active, can_back, can_fwd, thumbs, edit, dir)) = snap else { EndPaint(hwnd, &ps); return };
    BUSY.set(false);
    let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, cr.right, cr.bottom));
    let old = SelectObject(dc, bmp);
    let bg = CreateSolidBrush(if look::COMPACT { look::roles().toolbar } else { pal().bg });
    FillRect(dc, &cr, bg);
    DeleteObject(bg);
    backdrop(dc, cr);
    SetBkMode(dc, TRANSPARENT as i32);
    let l = layout(cr.right, labels.len());
    let hot = HOT.get();
    if look::COMPACT { fill(dc, rc(0, 0, cr.right, sc(27)), look::roles().title, 0); }
    let (f_txt, f_glyph, f_small, f_chip) = (font(13, 400, ui_face()) as HFONT, font(16, 400, winrust_common::style::icon_face()) as HFONT, font(12, 400, winrust_common::style::icon_face()) as HFONT, font(12, 400, ui_face()) as HFONT);
    let of = SelectObject(dc, f_txt);

    // tabs
    let drag = TABDRAG.get().filter(|d| d.moved);
    for (i, t) in l.tabs.iter().enumerate() {
        let on = i == active;
        let (th, ta) = (hv(TAB + i as i32, hot == TAB + i as i32 || hot == CLOSE + i as i32), hv(1000 + i as i32, on));
        let p = press_t(TAB + i as i32);
        let base = mix(mix(mix(pal().bg, pal().hover, th), pal().active, ta), pal().accent, 0.35 * p);
        let (picked, pulled) = drag.map_or((false, false), |d| (d.from == i, d.from == i && d.outside && (l.tabs.len() > 1 || !d.target.is_null())));
        // the dragged tab is dimmed in its old place (or lit while it is being pulled out into a new window)
        fill(dc, *t, if pulled { mix(base, pal().accent, 0.45) } else if picked { mix(base, pal().bg, 0.55) } else { base }, sc(8));
        if ta > 0.01 { fill(dc, rc(t.left + (t.right - t.left) / 2 - sc(12), t.bottom - sc(3), t.left + (t.right - t.left) / 2 + sc(12), t.bottom), mix(pal().active, pal().accent, ta), sc(3)); }
        SelectObject(dc, f_txt);
        text(dc, &labels[i], rc(t.left + sc(14), t.top, t.right - sc(if labels.len() > 1 || crate::panes::embedded() { 30 } else { 10 }), t.bottom), mix(pal().dim, pal().text, ta.max(th)), DT_LEFT);
        if (labels.len() > 1 || crate::panes::embedded()) && (on || th > 0.05) {
            let c = l.close[i];
            glow(dc, CLOSE + i as i32, c, mix(pal().bg, pal().active, ta), pal().hover, sc(6), hot == CLOSE + i as i32);
            SelectObject(dc, f_small);
            text(dc, "\u{E711}", c, mix(pal().dim, pal().text, if hot == CLOSE + i as i32 { 1.0 } else { 0.4 }), DT_CENTER);
        }
    }
    // where a dragged tab would land: the halo in that gap (also while a tab from another explorer is over this window),
    // and a ghost of a locally dragged tab following the pointer
    let local = drag.filter(|d| !d.outside && l.tabs.len() > 1);
    if let Some(slot) = local.map(|d| d.slot).or(REMOTE_HOVER.get()) {
        let n = l.tabs.len();
        let gx = if slot == 0 {
            l.tabs.first().map_or(sc(12), |t| t.left - sc(2))
        } else if slot >= n {
            l.tabs.last().map_or(sc(12), |t| t.right + sc(2))
        } else {
            l.tabs[slot].left - sc(2)
        };
        fill(dc, rc(gx - sc(5), sc(12), gx + sc(5), sc(32)), mix(pal().bg, pal().accent, 0.28), sc(5));
    }
    if let Some(d) = local {
        if let Some(from_t) = l.tabs.get(d.from) {
            let gw = (from_t.right - from_t.left).clamp(sc(76), sc(180));
            let gl = (d.x - gw / 2).clamp(sc(8), (cr.right - sc(8) - gw).max(sc(8)));
            let g = rc(gl, sc(11), gl + gw, sc(33));
            fill(dc, g, pal().accent, sc(8));
            fill(dc, rc(g.left + 1, g.top + 1, g.right - 1, g.bottom - 1), mix(pal().active, pal().accent, 0.10), sc(7));
            SelectObject(dc, f_txt);
            text(dc, &labels[d.from], rc(g.left + sc(10), g.top, g.right - sc(10), g.bottom), pal().text, DT_LEFT);
        }
    }
    glow(dc, PLUS, l.plus, pal().bg, pal().hover, sc(6), hot == PLUS);
    SelectObject(dc, f_small);
    text(dc, "\u{E710}", l.plus, pal().dim, DT_CENTER);

    SelectObject(dc, f_txt);
    crate::progress::draw_tab(dc, cr.right);

    // toolbar buttons
    SelectObject(dc, f_glyph);
    for (k, r, g, enabled) in [(BACK, l.back, "\u{E72B}", can_back || menus::quicknav::trail::can_back_in_start()), (FWD, l.fwd, "\u{E72A}", can_fwd), (UP, l.up, "\u{E74A}", true), (RELOAD, l.reload, "\u{E72C}", true), (SEARCH, l.search, "\u{E721}", true), (VIEW, l.view, if crate::recycle::visible() { "\u{EA37}" } else if thumbs { "\u{E80A}" } else { "\u{E8FD}" }, true), (MORE, l.more, "\u{E712}", true)] {
        let enabled = enabled && !disabled(k);
        if enabled { glow(dc, k, r, pal().bg, pal().hover, sc(8), hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }
    if l.quick_nav.right > l.quick_nav.left { super::quick_nav_button::paint(dc, l.quick_nav, hot); }
    // the details pane toggle: lit while the pane is shown
    let split = crate::panes::enabled();
    let base = if split { mix(pal().bg, pal().accent, 0.16) } else { pal().bg };
    let base = if hot == DUAL { pal().hover } else { base };
    fill(dc, l.dual, base, 0);
    let ink = if split { pal().accent } else { pal().text };
    let x = (l.dual.left + l.dual.right) / 2;
    let y = (l.dual.top + l.dual.bottom) / 2;
    let (half_width, h, line) = (sc(7), sc(6), sc(1));
    fill(dc, rc(x - half_width, y - h, x + half_width + line, y + h + line), ink, 0);
    for left in [x - half_width + line, x + line] {
        fill(dc, rc(left, y - h + line, left + half_width - line, y + h), base, 0);
    }
    let side_on = !disabled(SIDE) && crate::details::enabled();
    let side_base = if side_on { mix(pal().bg, pal().accent, 0.16) } else { pal().bg };
    if side_on { fill(dc, l.side, side_base, sc(8)); }
    if !disabled(SIDE) { glow(dc, SIDE, l.side, side_base, pal().hover, sc(8), hot == SIDE); }
    text(dc, "\u{E946}", l.side, if disabled(SIDE) { off() } else if side_on { pal().accent } else { pal().text }, DT_CENTER);

    // New button with its drop-down chevron
    if l.new.right > l.new.left {
        let ink = if disabled(NEW) { off() } else { pal().text };
        if !disabled(NEW) { glow(dc, NEW, l.new, pal().bg, pal().hover, sc(8), hot == NEW); }
        SelectObject(dc, f_glyph);
        text(dc, "\u{E710}", rc(l.new.left + sc(10), l.new.top, l.new.left + sc(26), l.new.bottom), ink, DT_CENTER);
        SelectObject(dc, f_txt);
        text(dc, new_label(), rc(l.new.left + sc(30), l.new.top, l.new.right - sc(20), l.new.bottom), ink, DT_LEFT);
        SelectObject(dc, f_small);
        text(dc, "\u{E70D}", rc(l.new.right - sc(20), l.new.top, l.new.right - sc(6), l.new.bottom), if disabled(NEW) { off() } else { pal().dim }, DT_CENTER);
        SelectObject(dc, f_glyph);
    }

    for (&i, r) in l.command_ids.visible().iter().zip(&l.cmds) {
        let key = CMD + i as i32;
        if !disabled(key) { glow(dc, key, *r, pal().bg, pal().hover, sc(8), hot == key); }
        text(dc, CMD_GLYPHS[i], *r, if disabled(key) { off() } else { pal().text }, DT_CENTER);
    }

    SelectObject(dc, if look::COMPACT { f_glyph } else { f_txt });
    for (i, r) in l.bin.iter().enumerate() {
        let key = BIN_ACTION + i as i32;
        let enabled = !disabled(key);
        if enabled { glow(dc, key, *r, pal().bg, pal().hover, 0, hot == key); }
        let label = if look::COMPACT { crate::recycle::bar_glyph(i) } else { crate::recycle::bar_label(i) };
        text(dc, label, *r, if enabled { pal().text } else { off() }, DT_CENTER);
    }
    // address pill: accent outline while it is being edited
    let focused = !edit.is_null() && GetFocus() == edit;
    let f = hv(2000, focused);
    fill(dc, l.pill, mix(pal().line, pal().accent, f), sc(18));
    fill(dc, rc(l.pill.left + 1, l.pill.top + 1, l.pill.right - 1, l.pill.bottom - 1), pill(), sc(17));
    SelectObject(dc, f_glyph);
    let searching = SEARCHING.with_borrow(|s| s.clone()).or_else(crate::recycle::query);
    text(dc, if searching.is_some() || asking() { "\u{E721}" } else { "\u{E838}" }, rc(l.pill.left + sc(10), l.pill.top, l.pill.left + sc(38), l.pill.bottom), mix(pal().dim, pal().accent, f), DT_CENTER);
    let sr = if let Some((chip_label, chip_w)) = scope_chip_metrics(hwnd, &dir, l.pill.right - l.pill.left) {
        let sr = rc((l.pill.right - sc(6) - chip_w).max(l.pill.left + sc(44)), l.pill.top + sc(5), l.pill.right - sc(6), l.pill.bottom - sc(5));
        SCOPE_RECT.set(sr);
        let chip_base = mix(pill(), pal().text, 0.08);
        fill(dc, sr, chip_base, sc(8));
        if !disabled(SCOPE) { glow(dc, SCOPE, sr, chip_base, pal().hover, sc(8), hot == SCOPE); }
        SelectObject(dc, f_chip);
        text(dc, &chip_label, sr, if hot == SCOPE && !disabled(SCOPE) { pal().text } else { pal().accent }, DT_CENTER);
        sr
    } else {
        let empty = rc(0, 0, 0, 0);
        SCOPE_RECT.set(empty);
        empty
    };
    // not being edited: the path as clickable parts, like Windows 11 Explorer ("C: > Users > me"); the edit box is hidden
    let mut crumbs = vec![];
    if !focused {
        let (x0, x1) = (l.pill.left + sc(40), if sr.right > sr.left { sr.left - sc(8) } else { l.pill.right - sc(12) });
        let (t, b) = (l.pill.top + sc(5), l.pill.bottom - sc(5));
        if let Some(q) = &searching {
            SelectObject(dc, f_txt);
            if crate::recycle::visible() {
                text(dc, q, rc(x0 + sc(8), l.pill.top, x1.max(x0 + sc(8)), l.pill.bottom), pal().text, DT_LEFT);
            } else {
                text(dc, &format!("Results for \u{201C}{q}\u{201D}"), rc(x0 + sc(6), l.pill.top, x1.max(x0 + sc(6)), l.pill.bottom), pal().accent, DT_LEFT);
            }
        } else {
            let mut parts = crumbs_of(&crate::menus::quicknav::trail::preview().unwrap_or_else(|| dir.clone()));
            if look::COMPACT && parts.len() == 1 && parts[0].0.ends_with(':') { parts[0].0.push('\\'); }
            SelectObject(dc, f_txt);
            let width = |s: &str| { let mut r = rc(0, 0, 0, 0); DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX); r.right + sc(16) };
            let chev = sc(18);
            let ws: Vec<i32> = parts.iter().map(|p| width(&p.0)).collect();
            // too long: drop parts from the left; a "..." part then opens the last one dropped
            let mut first = 0;
            while first + 1 < parts.len() && ws[first..].iter().sum::<i32>() + chev * (parts.len() - first) as i32 + width("\u{2026}") > x1 - x0 { first += 1; }
            let mut shown: Vec<(String, PathBuf, i32)> = vec![];
            if first > 0 { shown.push(("\u{2026}".into(), parts[first - 1].1.clone(), width("\u{2026}"))); }
            shown.extend(parts[first..].iter().zip(&ws[first..]).map(|(p, &wd)| (p.0.clone(), p.1.clone(), wd)));
            let mut x = x0;
            let last = shown.len().saturating_sub(1);
            for (i, (label, path, wd)) in shown.into_iter().enumerate() {
                let r = rc(x, t, (x + wd).min(x1), b);
                glow(dc, CRUMB + i as i32, r, pill(), pal().hover, sc(8), hot == CRUMB + i as i32);
                SelectObject(dc, f_txt);
                let bounds = if look::COMPACT { rc(r.left + sc(8), l.pill.top, r.right, l.pill.bottom) } else { r };
                text(dc, &label, bounds, if i == last { pal().text } else { mix(pal().dim, pal().text, if hot == CRUMB + i as i32 { 1.0 } else { 0.35 }) }, if look::COMPACT { DT_LEFT } else { DT_CENTER });
                crumbs.push((r, path));
                x = r.right;
                if i < last {
                    SelectObject(dc, f_small);
                    text(dc, "\u{E76C}", rc(x, t, x + chev, b), mix(pal().dim, pill(), 0.3), DT_CENTER);
                    x += chev;
                }
            }
        }
    }
    CRUMBS.set(crumbs);

    fill(dc, rc(0, cr.bottom - 1, cr.right, cr.bottom), pal().line, 0); // hairline under the chrome
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, of);
    for f in [f_txt, f_glyph, f_small, f_chip] { DeleteObject(f); }
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    if BUSY.get() { SetTimer(hwnd, 4, 16, None); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}
