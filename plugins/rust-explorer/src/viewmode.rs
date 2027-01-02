//! rust-explorer: the views of a folder window, named as in Explorer: extra large, large, medium and small icons, details.

use super::*;

/// The picture of "Small icons": a 16 px icon with the name beside it, no thumbnail.
pub(super) const SMALL: i32 = 16;
/// Menu ids: `FIRST + i` is `VIEWS[i]`, the one after them Details.
pub(super) const FIRST: usize = 50;
pub(super) const DETAILS: usize = FIRST + VIEWS.len();
const FULL_ROW: usize = DETAILS + 1;
const NAV_FIRST: usize = FULL_ROW + 1;
const ONEDRIVE: usize = NAV_FIRST + 5;
const DUAL_PANE: usize = ONEDRIVE + 1;
const ADD_FOLDER: usize = DUAL_PANE + 1;
const ACTION_COLUMN: usize = ADD_FOLDER + 1;
const QUICK_NAV: usize = ACTION_COLUMN + 1;
const HOVER: usize = QUICK_NAV + 1;
const DELAYS: [u32; 6] = [0, 150, 250, 400, 600, 1000];
const HIDDEN_ITEMS: usize = HOVER + DELAYS.len();
const FOLDER_FIRST: usize = HIDDEN_ITEMS + 1;
/// Picture sizes of the named icon views, in logical pixels.
const VIEWS: [i32; 4] = [256, 96, 48, SMALL];

static SMALL_ON: AtomicBool = AtomicBool::new(false);
/// The icon view shows small icons (no pictures).
pub(super) fn small() -> bool { SMALL_ON.load(Relaxed) }
/// The icon view's picture size, in logical pixels, is now `size`.
pub(super) fn size_set(size: i32) { SMALL_ON.store(size == SMALL, Relaxed); }

/// Which named view a picture of `size` logical pixels is: Ctrl+wheel also stops between the named sizes.
fn named(size: i32) -> usize {
    match size { 192.. => 0, 81.. => 1, 17.. => 2, _ => 3 }
}

pub(super) fn title() -> &'static str { t!("Просмотр", "View", ja: "表示", pt: "Exibir", zh: "查看", es: "Ver", de: "Ansicht", fr: "Affichage", tr: "Görünüm", tw: "檢視", ko: "보기", uk: "Перегляд") }
pub(super) fn large_label() -> &'static str { t!("Крупные значки", "Large icons", ja: "大きいアイコン", pt: "Ícones grandes", zh: "大图标", es: "Íconos grandes", de: "Große Symbole", fr: "Grandes icônes", tr: "Büyük simgeler", tw: "大圖示", ko: "큰 아이콘", uk: "Великі значки") }
pub(super) fn medium_label() -> &'static str { t!("Обычные значки", "Medium icons", ja: "中アイコン", pt: "Ícones médios", zh: "中等图标", es: "Íconos medianos", de: "Mittelgroße Symbole", fr: "Icônes moyennes", tr: "Orta boy simgeler", tw: "中圖示", ko: "보통 아이콘", uk: "Звичайні значки") }
pub(super) fn small_label() -> &'static str { t!("Мелкие значки", "Small icons", ja: "小さいアイコン", pt: "Ícones pequenos", zh: "小图标", es: "Íconos pequeños", de: "Kleine Symbole", fr: "Petites icônes", tr: "Küçük simgeler", tw: "小圖示", ko: "작은 아이콘", uk: "Дрібні значки") }

pub(super) fn details_label() -> &'static str { t!("Таблица", "Details", ja: "詳細", pt: "Detalhes", zh: "详细信息", es: "Detalles", de: "Details", fr: "Détails", tr: "Ayrıntılar", tw: "詳細資料", ko: "자세히", uk: "Таблиця") }

/// Adds the views to menu `m`, the one shown now ticked.
pub(super) unsafe fn append(m: HMENU) {
    let size = saved_thumb_size();
    let now = if ST.with_borrow(|st| st.thumbs) { FIRST + named(size) } else { DETAILS };
    let rows = [
        (0, "\u{E91B}", t!("Огромные значки", "Extra large icons", ja: "特大アイコン", pt: "Ícones extra grandes", zh: "超大图标", es: "Íconos muy grandes", de: "Extra große Symbole", fr: "Très grandes icônes", tr: "Çok büyük simgeler", tw: "超大圖示", ko: "아주 큰 아이콘", uk: "Величезні значки")),
        (1, "\u{E80A}", large_label()),
        (2, "\u{E8A9}", medium_label()),
        (3, "\u{E8FD}", small_label()),
        (4, "\u{EA37}", details_label()),
    ];
    for (i, glyph, label) in rows { unsafe { menu::item(m, FIRST + i, glyph, &format!("{label}\tCtrl+Shift+{}", if i == 4 { 6 } else { i + 1 }), FIRST + i == now && !menus::quicknav::enabled()) }; }
}

/// The view picked as menu id `id`.
pub(super) fn pick(h: HWND, id: usize) {
    if recycle::visible() { return; }
    if menus::quicknav::enabled() || menus::quicknav::hold::temporary(ST.with_borrow(|s| s.list)) { menus::quicknav::set(h,false); }
    match id.checked_sub(FIRST).and_then(|i| VIEWS.get(i)) {
        Some(&size) => set_thumb_size(h, size),
        None => set_thumbs(h, false),
    }
}

pub(crate) fn dual_title() -> &'static str { t!("Две панели", "Dual pane", ja: "2 ペイン", pt: "Dois painéis", zh: "双窗格", es: "Panel doble", de: "Zwei Fensterbereiche", fr: "Double volet", tr: "Çift bölme", tw: "雙窗格", ko: "이중 창", uk: "Дві панелі") }

pub(crate) fn dual_caption() -> String {
    use winrust_common::shortcuts::{Action, get};
    let key = get(Action::ExplorerDualPane);
    let title = dual_title();
    if key.is_none() { title.into() } else { format!("{title}\t{}", key.format()) }
}

pub(super) fn quick_nav_available() -> bool {
    ui::look::COMPACT && !desk() && !recycle::visible() && !ui::asking() && !ui::searching()
}

pub(super) fn toggle_quick_nav(h: HWND) {
    if !quick_nav_available() { return; }
    menus::quicknav::hold::toggle_folder_details(h);
    unsafe { InvalidateRect(ST.with_borrow(|st| st.tab), ptr::null(), 0); }
}

/// The toolbar's View button: its menu under it.
pub(super) fn drop_down(h: HWND) {
    let folders = pins::known_folders();
    let id = unsafe {
        let m = CreatePopupMenu();
        menu::item(m, DUAL_PANE, "", &dual_caption(), panes::enabled());
        let bin = recycle::visible();
        if bin {
            menu::item(m, DETAILS, "\u{EA37}", details_label(), true);
        } else if !showing_drives() { append(m); }
        if bin || !showing_drives() {
            menu::sep(m);
            menu::item(m, FULL_ROW, "", t!("Выделять всю строку", "Full-row selection", tw: "整列選取"), ui::preferences::full_row_select());
        }
        if ui::look::COMPACT && !bin {
            menu::item(m, HIDDEN_ITEMS, "", t!("Скрытые элементы", "Hidden items", tw: "隱藏的項目"), SHOW_HIDDEN.load(Relaxed));
            menu::item(m, QUICK_NAV, "\u{E8FD}", "Quick Nav", menus::quicknav::enabled());
            let hover = CreatePopupMenu();
            for (i, ms) in DELAYS.iter().enumerate() {
                let label = if *ms == 0 { t!("Выкл.", "Off", tw: "關閉").to_string() } else { format!("{ms} {}", t!("мс", "ms", tw: "毫秒")) };
                menu::item(hover, HOVER+i, "", &label, ui::preferences::hover_ms() == *ms);
            }
            menu::submenu(m, "", t!("Quick Nav: открытие при наведении", "Quick Nav: hover to open", tw: "快速導覽：滑鼠停留時開啟"), hover);
            menu::item(m, ACTION_COLUMN, "", t!("Один щелчок: папки и действия", "Single click: folders and file actions", tw: "按一下開啟資料夾或檔案動作"), ui::preferences::action_column());
        }
        ui::toolbar::append(m);
        let nav = CreatePopupMenu();
        menu::item(nav, NAV_FIRST + 4, "", t!("Быстрый доступ", "Quick access", tw: "快速存取"), ui::preferences::nav_visible(4));
        menu::item(nav, NAV_FIRST + 3, "", t!("Заголовок быстрого доступа", "Quick Access heading", tw: "快速存取標題"), ui::preferences::nav_visible(3));
        menu::item(nav, NAV_FIRST, "", t!("Главная", "Home", tw: "首頁"), ui::preferences::nav_visible(0));
        menu::item(nav, ADD_FOLDER, "", t!("Добавить папку…", "Add folder…", tw: "新增資料夾…"), false);
        let pinned = pins::load(&folders);
        for (i, folder) in folders.iter().enumerate() {
            let shown = pinned.iter().any(|path| pins::same_path(path, &folder.path));
            menu::item(nav, FOLDER_FIRST + i, "", folder.label, shown);
        }
        if env::var_os("OneDrive").is_some() {
            menu::item(nav, ONEDRIVE, "", "OneDrive", !ui::onedrive_hidden());
        }
        menu::sep(nav);
        menu::item(nav, NAV_FIRST + 1, "", t!("Корзина", "Recycle Bin", tw: "資源回收筒"), ui::preferences::nav_visible(1));
        menu::item(nav, NAV_FIRST + 2, "", pc_label(), ui::preferences::nav_visible(2));
        menu::submenu(m, "", t!("Панель навигации", "Navigation pane", tw: "導覽窗格"), nav);
        if ui::look::COMPACT { ui::look::theme_menu(m); }
        menu::track_at(h, m, ui::view_menu_anchor())
    };
    if unsafe { ui::toolbar::apply(h, id as usize) } { return; }
    if id as usize == DUAL_PANE {
        unsafe { panes::toggle(h); }
    } else if id as usize == QUICK_NAV {
        toggle_quick_nav(h);
    } else if id as usize == HIDDEN_ITEMS {
        ui::preferences::toggle_hidden(h);
    } else if (HOVER..HIDDEN_ITEMS).contains(&(id as usize)) {
        ui::preferences::set_hover_ms(DELAYS[id as usize-HOVER]);
    } else if id as usize == ACTION_COLUMN {
        ui::preferences::toggle_actions();
    } else if id as usize == ADD_FOLDER {
        add_folder(h);
    } else if id as usize == ONEDRIVE {
        change_onedrive(h, !ui::onedrive_hidden());
    } else if let Some(folder) = (id as usize).checked_sub(FOLDER_FIRST).and_then(|i| folders.get(i)) {
        if let Some(action) = ui::pin_action(&folder.path) { edit_pin(h, &folder.path, action); }
    } else if id as usize == FULL_ROW {
        ui::preferences::set_full_row_select(!ui::preferences::full_row_select());
        unsafe { InvalidateRect(if recycle::visible() { recycle::list_window() } else { ST.with_borrow(|st| st.list) }, ptr::null(), 0); }
    } else if (NAV_FIRST..NAV_FIRST + 5).contains(&(id as usize)) {
        ui::preferences::toggle_nav(id as usize - NAV_FIRST);
        let nav = ui::nav_window() as HWND;
        if !nav.is_null() { unsafe { ui::nav_scroll(nav, 0); } }
        ui::nav_dirty();
    } else if id > 0 && !ui::look::apply_theme(h, id as usize) { pick(h, id as usize); }
}

pub(crate) fn add_folder(h: HWND) {
    if let Some(folder) = choose_folder(h) {
        if matches!(ui::pin_action(&folder), Some(pins::Action::Pin)) {
            edit_pin(h, &folder, pins::Action::Pin);
        }
    }
}

fn choose_folder(h: HWND) -> Option<PathBuf> {
    use windows::Win32::{System::Com::*, UI::Shell::*};
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).ok()?;
        dialog.Show(Some(windows::Win32::Foundation::HWND(h as _))).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        use std::os::windows::ffi::OsStringExt;
        let folder = PathBuf::from(std::ffi::OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.0 as _));
        Some(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_has_a_name() {
        assert_eq!(VIEWS.map(named), [0, 1, 2, 3]);
        assert_eq!(THUMB_SIZES.map(named), [3, 2, 2, 2, 1, 1, 1, 0, 0]);
        assert!(VIEWS.iter().all(|s| THUMB_SIZES.contains(s)));
    }
}
