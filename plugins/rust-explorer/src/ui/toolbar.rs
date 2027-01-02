#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::menu;

// Stable identifiers keep a button's drawing, tooltip and command together.
const KEYS: [&str; CMD_GLYPHS.len()] = ["cut", "copy", "paste", "rename", "delete", "powershell", "powershell_admin"];
const FIRST: usize = 0x7600;
const RESET: usize = FIRST + KEYS.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Toolbar {
    order: [usize; KEYS.len()],
    count: usize,
}

impl Default for Toolbar {
    fn default() -> Self { Self { order: std::array::from_fn(|i| i), count: KEYS.len() } }
}

impl Toolbar {
    pub(super) fn parse(value: &str) -> Self {
        let mut bar = Self { count: 0, ..Self::default() };
        for name in value.split(',').map(str::trim) {
            if let Some(id) = KEYS.iter().position(|key| *key == name) {
                if !bar.visible().contains(&id) { bar.push(id); }
            }
        }
        if bar.count == 0 && value.trim() != "none" { return Self::default(); }
        bar
    }

    pub(super) fn encode(self) -> String {
        if self.count == 0 { return "none".into(); }
        self.visible().iter().map(|&id| KEYS[id]).collect::<Vec<_>>().join(", ")
    }

    pub(super) fn visible(&self) -> &[usize] { &self.order[..self.count] }

    fn push(&mut self, id: usize) {
        self.order[self.count] = id;
        self.count += 1;
    }

    fn toggle(&mut self, id: usize) {
        if let Some(pos) = self.visible().iter().position(|&cmd| cmd == id) {
            self.order.copy_within(pos+1..self.count, pos);
            self.count -= 1;
        } else {
            self.push(id);
        }
    }
}

unsafe fn save(h: HWND, bar: Toolbar) {
    preferences::save_toolbar(bar);
    let edit = ST.with_borrow(|s| s.edit);
    if !edit.is_null() {
        let chrome = GetParent(edit);
        place_edit(chrome);
        InvalidateRect(chrome, ptr::null(), 0);
    }
    crate::panes::update_other_theme();
    super::status_dirty(h);
}

pub(crate) unsafe fn append(parent: HMENU) {
    let m = CreatePopupMenu();
    let bar = preferences::toolbar();
    for id in bar.visible().iter().copied().chain((0..KEYS.len()).filter(|id| !bar.visible().contains(id))) {
        menu::item(m, FIRST + id, CMD_GLYPHS[id], tip_text(CMD + id as i32), bar.visible().contains(&id));
    }
    menu::sep(m);
    menu::item(m, RESET, "", t!("Восстановить панель", "Reset toolbar", tw: "重設工具列"), false);
    menu::submenu(parent, "", t!("Панель инструментов", "Toolbar", tw: "工具列"), m);
}

pub(crate) unsafe fn apply(h: HWND, id: usize) -> bool {
    if !(FIRST..=RESET).contains(&id) { return false; }
    let mut bar = preferences::toolbar();
    if id == RESET { bar = Toolbar::default(); } else { bar.toggle(id - FIRST); }
    save(h, bar);
    true
}

pub(super) unsafe fn context(chrome: HWND, key: i32) {
    let mut bar = preferences::toolbar();
    let id = (key - CMD) as usize;
    let Some(pos) = bar.visible().iter().position(|&cmd| cmd == id) else { return; };
    hide_tip(chrome);
    let h = GetParent(chrome);
    let m = CreatePopupMenu();
    if pos > 0 { menu::item(m, 1, "", t!("Сдвинуть влево", "Move left", tw: "向左移動"), false); }
    if pos + 1 < bar.count { menu::item(m, 2, "", t!("Сдвинуть вправо", "Move right", tw: "向右移動"), false); }
    menu::item(m, 3, "", t!("Скрыть с панели", "Hide from toolbar", tw: "從工具列隱藏"), false);
    menu::sep(m);
    append(m);
    match menu::track(h, m) {
        1 => bar.order.swap(pos, pos - 1),
        2 => bar.order.swap(pos, pos + 1),
        3 => bar.toggle(id),
        other => { apply(h, other as usize); return; }
    }
    save(h, bar);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_and_unknown_buttons_do_not_change_command_ids() {
        let mut bar = Toolbar::parse("powershell_admin, copy, missing, copy, paste");
        assert_eq!(bar.visible(), &[6, 1, 2]);
        bar.toggle(6);
        assert_eq!(bar.encode(), "copy, paste");
        bar.toggle(6);
        assert_eq!(Toolbar::parse(&bar.encode()).visible(), &[1, 2, 6]);
        assert!(Toolbar::parse("none").visible().is_empty());
        assert_eq!(Toolbar::parse("broken"), Toolbar::default());
    }
}
