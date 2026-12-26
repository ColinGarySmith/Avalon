use super::*;
use winrust_common::style::{self, Pal};

pub(crate) const COMPACT: bool = cfg!(feature = "shell-preview");
pub(crate) const FONT: i32 = 12; // Segoe UI 9 pt at 96 DPI
pub(crate) const DETAIL_ROW: i32 = if COMPACT { 22 } else { 40 };
pub(crate) const NAV_ROW: i32 = if COMPACT { 24 } else { 34 };
pub(crate) const NAV_HEAD: i32 = if COMPACT { 24 } else { 32 };
pub(crate) const NAV_DRIVE: i32 = if COMPACT { 44 } else { 52 };
pub(crate) const LIST_MARGIN: i32 = if COMPACT { 4 } else { 32 };
pub(crate) const CHROME_H: i32 = if COMPACT { 60 } else { 88 };
pub(crate) const STATUS_H: i32 = if COMPACT { 22 } else { 26 };
pub(crate) const ICON_X: i32 = if COMPACT { 8 } else { 16 };
pub(crate) const ICON_GAP: i32 = if COMPACT { 6 } else { 12 };
pub(crate) const CELL_PAD: i32 = if COMPACT { 6 } else { 10 };
pub(crate) const LABEL_PAD: i32 = 4;
pub(crate) fn roles() -> &'static style::phosphor::Roles {
    style::phosphor::get(super::preferences::colours())
}

pub fn pal() -> &'static Pal {
    if COMPACT { &roles().palette } else { style::pal() }
}

pub fn ui_face() -> &'static str {
    if COMPACT { style::PREVIEW_FACE } else { style::ui_face() }
}

pub(crate) fn light() -> bool { !COMPACT && style::style().light() }
pub(crate) fn square() -> bool { COMPACT || style::style().square() }
fn own_bg() -> bool { style::custom_colors().is_some_and(|c| c[0] != u32::MAX) }
pub fn listbg() -> u32 {
    if COMPACT || own_bg() { pal().bg } else if light() { style::card() } else { mix(pal().bg, 0, 0.22) }
}
pub fn pill() -> u32 {
    if COMPACT { roles().address } else if own_bg() || light() { mix(pal().bg, pal().text, 0.06) } else { mix(pal().bg, 0, 0.35) }
}

pub(crate) unsafe fn backdrop(dc: HDC, rect: RECT) {
    if !COMPACT { style::backdrop(dc, rect, sc(100) as f32 / 100.0); }
}

pub(super) const THEME: usize = 0x7500;
pub(crate) unsafe fn theme_menu(parent: HMENU) {
    let menu = palette_popup();
    let (selected, level) = preferences::colours();
    let title = format!("{}  ·  {level}%", style::phosphor::NAMES[selected]);
    crate::menu::submenu(parent, "", &title, menu);
}

pub(super) unsafe fn palette_popup() -> HMENU {
    let menu = CreatePopupMenu();
    let (selected, _) = preferences::colours();
    for (i, name) in style::phosphor::NAMES.iter().enumerate() {
        crate::menu::item(menu, THEME + i, "", name, i == selected);
    }
    crate::menu::sep(menu);
    for (offset, label) in ["−10%", "−1%", "100%", "+1%", "+10%"].iter().enumerate() {
        crate::menu::item(menu, THEME + 6 + offset, "", label, false);
    }
    crate::menu::sep(menu);
    let label = format!("{}  {}%…", super::picker::label(), preferences::strength());
    crate::menu::item(menu, THEME + 11, "", &label, false);
    menu
}

pub(crate) fn apply_theme(hwnd: HWND, id: usize) -> bool {
    if !COMPACT || !(THEME..THEME + 12).contains(&id) { return false; }
    let (index, level) = preferences::colours();
    match id - THEME {
        i @ 0..=5 => preferences::choose(i),
        11 => unsafe {
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut client);
            client.right = crate::panes::width(client.right);
            client.top = client.bottom - sc(STATUS_H);
            super::picker::open(hwnd, client);
            return true;
        },
        command => {
            let next = match command { 6 => level.saturating_sub(10), 7 => level.saturating_sub(1), 8 => 100, 9 => level + 1, _ => level + 10 };
            preferences::select_colours(index, next.clamp(60, 120));
        }
    }
    unsafe {
        restyle(hwnd);
        crate::panes::update_other_theme();
    }
    true
}
