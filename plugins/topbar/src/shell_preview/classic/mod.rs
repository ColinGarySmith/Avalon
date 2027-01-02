//! Classic Start uses native cascading menus with the preview's own drawing.
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODT_MENU};

mod catalog;
use catalog::{Action, Entry};

struct Row {
    label: String,
    action: Option<Action>,
    icon: Cell<Option<HICON>>,
}

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
}

pub(super) unsafe fn show(hwnd: HWND) {
    fly::close_now();
    let Some(bar) = bar_rect() else { return };
    let menu = CreatePopupMenu();
    if menu.is_null() { return; }
    let background = CreateSolidBrush(pal().bg);
    let mut rows = Vec::new();
    populate(menu, catalog::menu(), &mut rows);
    let info = MENUINFO {
        cbSize: size_of::<MENUINFO>() as u32,
        fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
        hbrBack: background,
        ..zeroed()
    };
    SetMenuInfo(menu, &info);
    ROWS.set(rows);
    let top = at_top();
    let y = if top { bar.bottom } else { bar.top };
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | if top { TPM_TOPALIGN } else { TPM_BOTTOMALIGN };
    let exclude = TPMPARAMS { cbSize: size_of::<TPMPARAMS>() as u32, rcExclude: bar };
    force_fg(hwnd);
    let id = TrackPopupMenuEx(menu, flags, bar.left, y, hwnd, &exclude) as usize;
    DestroyMenu(menu);
    DeleteObject(background);
    let rows = ROWS.take();
    for icon in rows.iter().filter_map(|row| row.icon.get()).filter(|icon| !icon.is_null()) {
        DestroyIcon(icon);
    }
    let action = id.checked_sub(1).and_then(|index| rows.into_iter().nth(index)).and_then(|row| row.action);
    match action {
        Some(Action::Launch(path)) => open(&wide(&path.to_string_lossy())),
        Some(Action::OpenFolder(path)) => open_in_avalon(hwnd, Some(&path.to_string_lossy())),
        Some(Action::Search) => fly::toggle(fly::Kind::Start),
        Some(Action::ThisPc) => open_in_avalon(hwnd, Some(i18n::THIS_PC)),
        Some(Action::Run) => run_box(),
        Some(Action::Power(id, action)) => {
            if ask_power(id) {
                thread::spawn(move || { let _ = action.run(); });
            }
        }
        None => {}
    }
}

pub(super) unsafe fn open_in_avalon(owner: HWND, target: Option<&str>) {
    let args = ["--new-window", target.unwrap_or_default()];
    let launched = std::env::current_exe().ok().and_then(|exe| winrust_common::avalon_start::explorer_beside(&exe))
        .is_some_and(|exe| i18n::launch::executable_args(&exe, &args[..1+usize::from(target.is_some())]));
    if !launched {
        MessageBoxW(owner, wide(t!("Не удалось открыть Avalon Explorer.", "Could not open Avalon Explorer. Keep it beside the taskbar preview.", tw: "無法開啟 Avalon 檔案總管。請將它放在與工作列預覽程式相同的資料夾。")).as_ptr(),
            wide("Avalon").as_ptr(), MB_OK | MB_ICONWARNING);
    }
}

unsafe fn populate(menu: HMENU, entries: Vec<Entry>, rows: &mut Vec<Row>) {
    for entry in entries {
        let label = entry.label().to_owned();
        let mut child = null_mut();
        let mut enabled = true;
        let action = match entry {
            Entry::Folder(_, entries) => {
                child = CreatePopupMenu();
                if child.is_null() { continue; }
                populate(child, entries, rows);
                None
            }
            Entry::Item(_, action) => Some(action),
            Entry::Empty => { enabled = false; None }
        };
        let mut text = wide(&label);
        rows.push(Row { label, action, icon: Cell::new(None) });
        let item = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_ID | MIIM_DATA | MIIM_FTYPE | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU,
            fType: MFT_OWNERDRAW,
            fState: if enabled { MFS_ENABLED } else { MFS_DISABLED },
            wID: rows.len() as u32,
            hSubMenu: child,
            dwItemData: rows.len(),
            dwTypeData: text.as_mut_ptr(),
            ..zeroed()
        };
        if InsertMenuItemW(menu, GetMenuItemCount(menu) as u32, 1, &item) == 0 && !child.is_null() {
            DestroyMenu(child);
        }
    }
}

pub(super) unsafe fn measure(lp: LPARAM) -> LRESULT {
    let item = &mut *(lp as *mut MEASUREITEMSTRUCT);
    if item.CtlType != ODT_MENU { return 0; }
    ROWS.with_borrow(|rows| {
        if let Some(row) = item.itemData.checked_sub(1).and_then(|i| rows.get(i)) {
            let icon = if look::get().start_icons { icon_size() as i32 } else { 0 };
            item.itemWidth = sc((row.label.chars().count() as i32 * 8 + 28 + icon).clamp(130, 360)) as u32;
            item.itemHeight = sc(23.max(icon + 4)) as u32;
        }
    });
    1
}

pub(super) unsafe fn draw(lp: LPARAM) -> LRESULT {
    let item = &*(lp as *const DRAWITEMSTRUCT);
    if item.CtlType != ODT_MENU { return 0; }
    ROWS.with_borrow(|rows| {
        let Some(row) = item.itemData.checked_sub(1).and_then(|i| rows.get(i)) else { return };
        let rc = item.rcItem;
        let selected = item.itemState & ODS_SELECTED != 0;
        let p = pal();
        let color = if item.itemState & (ODS_GRAYED | ODS_DISABLED) != 0 { p.dim } else { p.text };
        fill(item.hDC, rc, if selected { p.active } else { p.bg }, 0);
        if selected {
            fill(item.hDC, RECT { right: rc.left + sc(2), ..rc }, p.accent, 0);
        }
        let font = CreateFontW(-sc(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
        let previous = SelectObject(item.hDC, font);
        let mode = SetBkMode(item.hDC, TRANSPARENT as i32);
        let mut left = rc.left + sc(10);
        if look::get().start_icons {
            let px = sc(icon_size() as i32);
            if let Some(Action::Launch(path)) = &row.action {
                let icon = row.icon.get().unwrap_or_else(|| {
                    let icon = item_icon(&path.to_string_lossy(), px);
                    row.icon.set(Some(icon));
                    icon
                });
                if !icon.is_null() {
                    DrawIconEx(item.hDC, left, (rc.top + rc.bottom - px) / 2, icon, px, px, 0, null_mut(), DI_NORMAL);
                }
            }
            left += px + sc(6);
        }
        let label = RECT { left, right: rc.right - sc(26), ..rc };
        text(item.hDC, &row.label, label, color, DT_LEFT);
        SetBkMode(item.hDC, mode);
        SelectObject(item.hDC, previous);
        DeleteObject(font);
    });
    1
}
