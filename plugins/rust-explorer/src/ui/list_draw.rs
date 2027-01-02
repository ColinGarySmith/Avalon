#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};
use winrust_common::{lang, Lang, t, tf};

/// Today's and yesterday's local date texts, the days `friendly_date_in` names. Made once for a batch of rows, so a
/// batch converts each row's time once instead of three times.
pub(crate) struct Days { pub(crate) today: String, pub(crate) yest: String }

pub(crate) fn days_now() -> Days {
    let mut now: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now) };
    let now = (now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64;
    Days { today: date_text(now), yest: date_text(now.saturating_sub(864_000_000_000)) } // 24 h in 100 ns ticks
}

/// "Today, 09:48" / "Yesterday, 21:50" for recent files, the plain date otherwise.
pub(crate) fn friendly_date(ft: u64) -> String { friendly_date_in(date_text(ft), &days_now()) }

/// `friendly_date` of the date text `s` (from `date_text`) against `days`.
pub(crate) fn friendly_date_in(s: String, days: &Days) -> String {
    let (today, yest) = (&days.today, &days.yest);
    match s.get(..10) {
        Some(d) if s.len() >= 16 && today.get(..10) == Some(d) => tf!("Сегодня, {}", "Today, {}", ja: "今日 {}", pt: "Hoje, {}", zh: "今天 {}", es: "Hoy, {}", de: "Heute, {}", fr: "Aujourd’hui, {}", tr: "Bugün, {}", tw: "今天 {}", uk: "Сьогодні, {}", &s[11..]),
        Some(d) if s.len() >= 16 && yest.get(..10) == Some(d) => tf!("Вчера, {}", "Yesterday, {}", ja: "昨日 {}", pt: "Ontem, {}", zh: "昨天 {}", es: "Ayer, {}", de: "Gestern, {}", fr: "Hier, {}", tr: "Dün, {}", tw: "昨天 {}", uk: "Учора, {}", &s[11..]),
        _ => s,
    }
}

/// "3 items" with the right plural: the status line counts rows and the selection.
pub(crate) fn items_text(k: usize) -> String {
    match lang!() {
        Lang::Ru => match (k % 10, k % 100) {
            (1, x) if x != 11 => format!("{k} объект"),
            (2..=4, x) if !(12..=14).contains(&x) => format!("{k} объекта"),
            _ => format!("{k} объектов"),
        },
        Lang::Uk => match (k % 10, k % 100) {
            (1, x) if x != 11 => format!("{k} об'єкт"),
            (2..=4, x) if !(12..=14).contains(&x) => format!("{k} об'єкти"),
            _ => format!("{k} об'єктів"),
        },
        Lang::Ja => format!("{k} 個の項目"),
        Lang::Pt => format!("{k} ite{}", if k == 1 { "m" } else { "ns" }),
        Lang::Zh => format!("{k} 个项目"),
        Lang::ZhTw => format!("{k} 個項目"),
        Lang::Tr => format!("{k} öğe"),
        Lang::Ko => format!("{k}개 항목"),
        Lang::Fr => format!("{k} élément{}", if k == 1 { "" } else { "s" }),
        Lang::De => format!("{k} Element{}", if k == 1 { "" } else { "e" }),
        Lang::Es => format!("{k} elemento{}", if k == 1 { "" } else { "s" }),
        Lang::En | Lang::Cs => format!("{k} item{}", if k == 1 { "" } else { "s" }),
    }
}

/// Top of the empty area below the last details row, or `None` when rows fill the view.
pub(crate) fn empty_below_top(hdr_h: i32, last_bottom: Option<i32>, client_bottom: i32) -> Option<i32> {
    let top = last_bottom.unwrap_or(hdr_h).max(hdr_h);
    (top < client_bottom).then_some(top)
}

/// Paints over comctl32's themed `LVP_COLUMNDETAIL` divider lines below the last row in Details view.
pub(crate) unsafe fn clear_below_rows(list: HWND, dc: HDC, cr: RECT, count: isize) {
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    let mut hr: RECT = std::mem::zeroed();
    let hdr_h = if !hdr.is_null() && GetWindowRect(hdr, &mut hr) != 0 { hr.bottom - hr.top } else { 0 };
    let last_bottom = if count > 0 {
        let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
        if SendMessageW(list, LVM_GETITEMRECT, (count - 1) as usize, &mut r as *mut _ as isize) != 0 { Some(r.bottom) } else { Some(cr.bottom) }
    } else {
        None
    };
    if let Some(top) = empty_below_top(hdr_h, last_bottom, cr.bottom) {
        let b = CreateSolidBrush(listbg());
        FillRect(dc, &rc(0, top, cr.right, cr.bottom), b);
        DeleteObject(b);
    }
}

/// The details rows, painted by hand (NM_CUSTOMDRAW of the list): a rounded accent pill with a marker for the selection,
/// a soft one under the pointer, the name bright and the rest dimmed. The thumbnail view keeps the list's own drawing.
pub unsafe fn list_draw(lp: LPARAM) -> LRESULT {
    let cd = &*(lp as *const NMLVCUSTOMDRAW);
    let list = cd.nmcd.hdr.hwndFrom;
    let (drives, thumbs, grouped_icons) = ST.with(|c| c.try_borrow().map_or((false, true, false), |s| (this_pc(&s.dir) && !searching(), s.thumbs, s.grouped_icons && s.glist == list)));
    if grouped_icons { return grouped_icons_draw(lp); } // the system list's date headings, repainted like the details ones
    if thumbs && !drives {
        // the list paints the pictures and labels; the drag box sits above them
        return match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYPOSTPAINT as isize,
            CDDS_POSTPAINT => {
                let list = cd.nmcd.hdr.hwndFrom;
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(list, &mut cr);
                if let Some(mr) = marquee_rect_for(list) { draw_marquee(cd.nmcd.hdc, cr, mr); }
                CDRF_DODEFAULT as isize
            }
            _ => CDRF_DODEFAULT as isize,
        };
    }
    let dc = cd.nmcd.hdc;
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
        CDDS_POSTPAINT => {
            let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
            let mut hr: RECT = std::mem::zeroed();
            let mut top = 0;
            if !hdr.is_null() { GetClientRect(hdr, &mut hr); top = hr.bottom; }
            let n = SendMessageW(list, LVM_GETITEMCOUNT, 0, 0);
            clear_below_rows(list, dc, cr, n);
            // The Explorer list theme draws column lines in the body, but the rows painted above cover them. Draw the
            // dividers over the whole body so they pass over the rows too, aligned with the header separators.
            let mut x = 0;
            for k in 0..4 {
                x += SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32;
                if x > 1 && x <= cr.right { fill(dc, rc(x - 1, top, x, cr.bottom), pal().line, 0); }
            }
            if n == 0 {
                // an empty folder says so instead of showing a blank list
                let (f_big, f_txt) = (font(40, 400, winrust_common::style::icon_face()) as HFONT, font(14, 400, ui_face()) as HFONT);
                SetBkMode(dc, TRANSPARENT as i32);
                let mid = cr.bottom / 3;
                let of = SelectObject(dc, f_big);
                text(dc, "\u{E8B7}", rc(0, mid - sc(40), cr.right, mid + sc(10)), mix(listbg(), pal().dim, 0.5), DT_CENTER);
                SelectObject(dc, f_txt);
                let msg = if SEARCHING.with_borrow(|s| s.is_some()) {
                    if crate::finding::search_live() {
                        t!("Поиск…", "Searching…", ja: "検索中…", pt: "Procurando…", zh: "正在搜索…", es: "Buscando…", de: "Suche…", fr: "Recherche en cours…", tr: "Aranıyor…", tw: "搜尋中…", ko: "검색 중…", uk: "Пошук…")
                    } else {
                        t!("Ничего не найдено", "Nothing found", ja: "何も見つかりません", pt: "Nada encontrado", zh: "未找到任何内容", es: "No se encontró nada", de: "Nichts gefunden", fr: "Aucun résultat", tr: "Bir şey bulunamadı", tw: "找不到任何項目", ko: "검색 결과가 없습니다", uk: "Нічого не знайдено")
                    }
                } else {
                    t!("Эта папка пуста", "This folder is empty", ja: "このフォルダーは空です", pt: "Esta pasta está vazia", zh: "此文件夹为空", es: "Esta carpeta está vacía", de: "Dieser Ordner ist leer", fr: "Ce dossier est vide", tr: "Bu klasör boş", tw: "此資料夾是空的", ko: "이 폴더는 비어 있습니다", uk: "Ця тека порожня")
                };
                text(dc, msg, rc(0, mid + sc(14), cr.right, mid + sc(40)), pal().dim, DT_CENTER);
                SelectObject(dc, of);
                DeleteObject(f_big);
                DeleteObject(f_txt);
            }
            if let Some(mr) = marquee_rect_for(list) {
                draw_marquee(dc, rc(0, top, cr.right, cr.bottom), mr); // the drag box sits above the margins and the rows
            }
            CDRF_DODEFAULT as isize
        }
        CDDS_ITEMPREPAINT => {
            let i = cd.nmcd.dwItemSpec;
            let row = ST.with(|c| {
                let st = c.try_borrow().ok()?;
                let r = st.rows.get(i)?;
                let fetch = (r.icon < 0 && !r.hdr).then(|| (st.dir.clone(), r.name.clone(), r.dir));
                Some((r.name.clone(), r.dir, r.time, r.size, r.icon, r.hdr, r.grp, fetch))
            });
            let Some((name, is_dir, time, size, mut icon, hdr, grp, fetch)) = row else { return CDRF_DODEFAULT as isize };
            if let Some((dir, fname, fdir)) = fetch {
                icon = icon_soon(GetParent(list), &dir, i, &fname, fdir);
            }
            let clip = if hdr || !clipcue::any() { clipcue::NONE } else { clipcue::state(&ST.with_borrow(|st| st.dir.join(&name))) };
            let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
            SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
            let right = columns_right(cr.right);
            let row_r = rc(0, r.top, cr.right, r.bottom);
            let b = CreateSolidBrush(listbg());
            FillRect(dc, &row_r, b);
            DeleteObject(b);
            if hdr {
                // a date heading: a chevron (folded / unfolded) and its name in the accent colour, never highlighted
                let folded = ST.with_borrow(|st| (st.collapsed >> (grp.clamp(0, 7) as u8)) & 1 != 0);
                draw_group_heading(dc, rc(r.left, r.top, right, r.bottom), &name[1..], folded, ROWHOT.get() == i as isize);
                return CDRF_SKIPDEFAULT as isize;
            }
            let state = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED | LVIS_FOCUSED) as isize) as u32;
            let sel = state & (LVIS_SELECTED | LVIS_DROPHILITED) != 0;
            let hot = ROWHOT.get() == i as isize;
            let focus = GetFocus() == list;
            let pill = card_rect(r, cr);
            let cw = [0, 1, 2, 3].map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32);
            let x = [r.left, r.left + cw[0], r.left + cw[0] + cw[1], r.left + cw[0] + cw[1] + cw[2]];
            let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
            let (mut iw, mut ih) = (0, 0);
            ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
            let (f_name, f_det) = list_fonts();
            SetBkMode(dc, TRANSPARENT as i32);
            let of = SelectObject(dc, f_name as HFONT);
            let shown = detail_name(&name, drives);
            let mut label = name_cell(r, x[1], iw);
            let mark = (names_only() && !drives && (is_dir || crate::menus::quicknav::play::runnable(std::ffi::OsStr::new(&name))))
                .then(|| crate::menus::quicknav::play::root_mark(list, r));
            if let Some(area) = mark { label.right = label.right.min(area.left); }
            let focused = focus && state & LVIS_FOCUSED != 0;
            let editing = EDIT_ROW.get() == i as isize;
            if !(look::COMPACT && editing) && (sel || hot || focused || clip == clipcue::COPY) {
                let mark = if preferences::full_row_select() { pill } else { label_bounds(dc, &shown, r, label, x[1]) };
                if sel || hot { fill(dc, mark, if sel { pal().active } else { pal().hover }, 0); }
                if focused || clip == clipcue::COPY { frame_mark(dc, mark); }
            }
            let (ix, iy) = (x[0] + sc(look::ICON_X), (pill.top + pill.bottom - ih) / 2);
            if icon >= 0 && clip == clipcue::CUT { draw_dimmed(himl, icon, dc, ix, iy, iw, ih); }
            else if icon >= 0 && !(look::COMPACT && is_dir && !drives && draw_stock_folder(dc, icon, ix, iy, iw, ih)) {
                draw_file_icon(himl,icon,dc,ix,iy,iw,ih);
            }
            if editing && look::COMPACT {
                let er = EDIT_RECT.get();
                let pad = sc(look::LABEL_PAD);
                let frame = rc(er.left - pad, label.top, er.right + pad, label.bottom);
                fill(dc, frame, look::roles().outline, 0);
                fill(dc, rc(frame.left + 1, frame.top + 1, frame.right - 1, frame.bottom - 1), self::pill(), 0);
            } else if editing {
                let er = EDIT_RECT.get();
                let frame = rc(er.left - sc(5), (er.top - sc(3)).max(pill.top), er.right + sc(5), (er.bottom + sc(3)).min(pill.bottom));
                fill(dc, frame, pal().line, sc(5));
                fill(dc, rc(frame.left + 1, frame.top + 1, frame.right - 1, frame.bottom - 1), self::pill(), sc(4));
                fill(dc, rc(frame.left + 1, frame.bottom - sc(2), frame.right - 1, frame.bottom), pal().accent, sc(2));
            } else {
                text(dc, &shown, label, pal().text, DT_LEFT);
                if let Some(area) = mark { crate::menus::quicknav::play::paint(dc,area,is_dir); }
            }
            SelectObject(dc, f_det as HFONT);
            let dim = pal().dim;
            let pad = sc(look::CELL_PAD);
            let details = if drives { drive_text(&name, 1) } else { detail_date(time) };
            text(dc, &details, rc(x[1] + pad, pill.top, x[2] - pad, pill.bottom), dim, DT_LEFT);
            let kind = if drives { drive_text(&name, 2) } else { type_text(&name, is_dir) };
            text(dc, &kind, rc(x[2] + pad, pill.top, x[3] - pad, pill.bottom), dim, DT_LEFT | DT_PATH_ELLIPSIS);
            if drives || size != SIZE_UNKNOWN { // folders show their size once the background walk has found it
                let capacity = if drives { drive_text(&name, 3) } else { size_text(size) };
                text(dc, &capacity, rc(x[3] + pad, pill.top, x[3] + cw[3] - pad, pill.bottom), dim, DT_RIGHT);
            }
            SelectObject(dc, of);
            CDRF_SKIPDEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

fn detail_date(time: u64) -> String {
    if look::COMPACT { date_text(time) } else { friendly_date(time) }
}

pub(crate) unsafe fn frame_mark(dc: HDC, rect: RECT) {
    let brush = CreateSolidBrush(if look::COMPACT { look::roles().outline } else { pal().accent });
    FrameRect(dc, &rect, brush);
    DeleteObject(brush);
}

thread_local! {
    static STOCK_FOLDER: Cell<i32> = const { Cell::new(-1) };
    static FOLDER: Cell<(u32, HBRUSH)> = const { Cell::new((0, ptr::null_mut())) };
}

pub(crate) fn init_details_icons() {
    if look::COMPACT { STOCK_FOLDER.set(stock_icon(SIID_FOLDER)); }
}

unsafe fn draw_stock_folder(dc: HDC, icon: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    if icon != STOCK_FOLDER.get() || w < 8 || h < 8 { return false; }
    draw_folder_glyph(dc, x, y, w, h);
    true
}

pub(crate) unsafe fn draw_file_icon(himl: isize, icon: i32, dc: HDC, ix: i32, iy: i32, iw: i32, ih: i32) {
    if !look::COMPACT || !preferences::tint() || !super::tint::draw(himl as _, icon, dc, rc(ix, iy, ix + iw, iy + ih)) {
        ImageList_Draw(himl as _, icon, dc, ix, iy, ILD_TRANSPARENT);
    }
}

pub(crate) unsafe fn draw_folder_glyph(dc: HDC, x: i32, y: i32, w: i32, h: i32) {
    let ink = look::roles().folder;
    let (last, mut brush) = FOLDER.get();
    if brush.is_null() || last != ink {
        if !brush.is_null() { DeleteObject(brush); }
        brush = CreateSolidBrush(ink);
        FOLDER.set((ink, brush));
    }
    {
        FillRect(dc, &rc(x + 1, y + h / 5, x + w / 2, y + h / 2), brush);
        FillRect(dc, &rc(x + 1, y + h / 3, x + w - 1, y + h - 2), brush);
    }
}
