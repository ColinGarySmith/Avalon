use super::*;
use std::borrow::Cow;

thread_local! {
    static WIDTHS: RefCell<HashMap<String, i32>> = RefCell::new(HashMap::new());
}

pub(super) fn clear_detail_widths() { WIDTHS.with_borrow_mut(HashMap::clear); }

pub(super) fn detail_name(name: &str, drives: bool) -> Cow<'_, str> {
    if drives { return Cow::Owned(drive_text(name, 0)); }
    let path = Path::new(name);
    let raw = if path.is_absolute() { path.file_name().and_then(|p| p.to_str()).unwrap_or(name) } else { name };
    if look::COMPACT { Cow::Borrowed(raw) } else { Cow::Owned(crate::shown_name(raw, false)) }
}

pub(crate) fn name_cell(row: RECT, column_end: i32, icon_width: i32) -> RECT {
    rc(row.left + sc(look::ICON_X) + icon_width + sc(look::ICON_GAP),
        row.top + sc(CARD_TOP), column_end - sc(look::CELL_PAD), row.bottom - sc(CARD_BOTTOM))
}

unsafe fn width(name: &str, dc: HDC) -> i32 {
    if let Some(n) = WIDTHS.with_borrow(|widths| widths.get(name).copied()) { return n; }
    let n = label_width(dc, name);
    WIDTHS.with_borrow_mut(|widths| {
        if widths.len() >= 2048 { widths.clear(); }
        widths.insert(name.to_owned(), n);
    });
    n
}

pub(crate) unsafe fn label_bounds(dc: HDC, name: &str, row: RECT, cell: RECT, column_end: i32) -> RECT {
    let pad = sc(look::LABEL_PAD);
    let right = (cell.left + width(name, dc) + pad).min(column_end);
    rc(row.left + sc(look::ICON_X) - pad, cell.top, right, cell.bottom)
}

/// Same extent as the painted label. Only an uncached item needs a DC.
pub(crate) unsafe fn list_label_bounds(list: HWND, name: &str, row: RECT) -> Option<RECT> {
    let end = row.left + SendMessageW(list, LVM_GETCOLUMNWIDTH, 0, 0) as i32;
    let (mut iw, mut ih) = (0, 0);
    let il = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
    ImageList_GetIconSize(il as _, &mut iw, &mut ih);
    let cell = name_cell(row, end, iw);
    let pad = sc(look::LABEL_PAD);
    if let Some(n) = WIDTHS.with_borrow(|widths| widths.get(name).copied()) {
        return Some(rc(row.left + sc(look::ICON_X) - pad, cell.top, (cell.left + n + pad).min(end), cell.bottom));
    }
    let dc = GetDC(list);
    if dc.is_null() { return None; }
    let old = SelectObject(dc, list_fonts().0 as HFONT);
    let bound = label_bounds(dc, name, row, cell, end);
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    Some(bound)
}

pub(super) unsafe fn detail_bounds(list: HWND, i: usize, row: RECT) -> Option<RECT> {
    ST.with(|st| {
        let st = st.try_borrow().ok()?;
        let item = st.rows.get(i)?;
        if item.hdr { return None; }
        let name = detail_name(&item.name, this_pc(&st.dir) && !searching());
        list_label_bounds(list, &name, row)
    })
}

/// A drop on metadata or unused Name space belongs to the open folder.
/// Full-row *selection* must never widen a file operation's target.
pub(crate) unsafe fn drop_item(list: HWND, pt: POINT) -> isize {
    unsafe {
        let mut hit: LVHITTESTINFO = std::mem::zeroed();
        hit.pt = pt;
        let candidate = put(list, LVM_HITTEST, 0, &mut hit as *mut _ as isize);
        if candidate < 0 || !look::COMPACT || desk() || put(list, LVM_GETVIEW, 0, 0) != LV_VIEW_DETAILS as isize {
            return candidate;
        }
        let mut row = rc(LVIR_BOUNDS as i32, 0, 0, 0);
        if put(list, LVM_GETITEMRECT, candidate as usize, &mut row as *mut _ as isize) == 0 { return -1; }
        if detail_bounds(list, candidate as usize, row).is_some_and(|bounds| inside(&bounds, pt.x, pt.y)) {
            candidate
        } else {
            -1
        }
    }
}

#[cfg(all(test, feature = "shell-preview"))]
#[test]
fn details_pitch_and_name_bounds_scale_at_100_125_and_150_percent() {
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_POPUP | LVS_REPORT | LVS_OWNERDATA,
            0, 0, 500, 380, ptr::null_mut(), ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
        assert!(!list.is_null());
        col(list, 0, "Name", 360);
        col(list, 1, "Date modified", 120);
        put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_FULLROWSELECT as usize, LVS_EX_FULLROWSELECT as isize);
        put(list, LVM_SETITEMCOUNT, 2, 0);
        ST.with_borrow_mut(|st| st.rows = vec![row("A.txt".into(), None), row("Longer file name.txt".into(), None)]);
        for (dpi, expected) in [(96, 22), (120, 28), (144, 33)] {
            set_dpi(dpi);
            clear_detail_widths();
            FONTS.set((0, 0));
            let (name, detail) = list_fonts();
            SendMessageW(list, WM_SETFONT, name as usize, 0);
            row_height(list, true);
            let mut rect = rc(LVIR_BOUNDS as i32, 0, 0, 0);
            assert_ne!(put(list, LVM_GETITEMRECT, 0, &mut rect as *mut _ as isize), 0);
            assert!((expected..=expected + 1).contains(&(rect.bottom - rect.top)), "{}", rect.bottom - rect.top);
            let short = detail_bounds(list, 0, rect).unwrap();
            let long = detail_bounds(list, 1, rect).unwrap();
            assert!(short.right < long.right && long.right < 300);
            let at = |x| drop_item(list, POINT { x, y: (rect.top + rect.bottom) / 2 });
            assert_eq!(at(short.left + sc(5)), 0, "icon at {dpi} DPI");
            assert_eq!(at(short.right - 1), 0, "filename at {dpi} DPI");
            assert_eq!(at(short.right), -1, "padding after name at {dpi} DPI");
            assert_eq!(at(315), -1, "empty Name space at {dpi} DPI");
            assert_eq!(at(400), -1, "Date modified at {dpi} DPI");
            assert!(inside(&short, short.left + sc(4), short.top + 1));
            assert!(!inside(&short, short.right + 1, short.top + 1));
            DeleteObject(name as _);
            DeleteObject(detail as _);
        }
        row_height(list, false);
        DestroyWindow(list);
    }
}
