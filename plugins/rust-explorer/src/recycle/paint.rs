//! rust-explorer --bin: sorting, layout metrics, header painting, and row drawing.
use super::*;
use crate::ui::{self, look};
use crate::{icon_of, name_key, put, size_text, sort_by};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::{Controls::*, Input::KeyboardAndMouse::GetFocus, Shell::{SHGSI_ICON, SHGSI_LARGEICON, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_RECYCLER, SIID_RECYCLERFULL}, WindowsAndMessaging::*};
use winrust_common::{style::mix, t, tf};

/// Orders the items by the sorted column: 0 name, 1 original folder, 2 date deleted, 3 size.
pub(super) fn sort(v: &mut [Item], col: usize, asc: bool) {
    let name = |i: &Item| i.orig.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = |i: &Item| i.orig.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match col {
        1 => sort_by(v, asc, |i| name_key(&dir(i))),
        2 => sort_by(v, asc, |i| i.deleted),
        3 => sort_by(v, asc, |i| i.size),
        _ => sort_by(v, asc, |i| name_key(&name(i))),
    }
}

/// The search: every word of `q` somewhere in the item's original path, case ignored.
pub(super) fn matches(it: &Item, q: &str) -> bool {
    let p = it.orig.to_string_lossy().to_lowercase();
    q.split_whitespace().all(|w| p.contains(&w.to_lowercase()))
}

pub(super) fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
pub(super) fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }
pub(crate) fn title() -> &'static str { t!("Корзина", "Recycle Bin", ja: "ごみ箱", pt: "Lixeira", zh: "回收站", es: "Papelera de reciclaje", de: "Papierkorb", fr: "Corbeille", tr: "Geri Dönüşüm Kutusu", tw: "資源回收筒", ko: "휴지통", uk: "Кошик") }

pub(super) fn fonts() -> [HFONT; 4] {
    if FONTS.get()[0] == 0 {
        FONTS.set([crate::ui::font(22, 600, crate::ui::ui_face()), crate::ui::font(14, 500, crate::ui::ui_face()), crate::ui::font(13, 400, crate::ui::ui_face()), crate::ui::font(14, 400, winrust_common::style::icon_face())]);
    }
    FONTS.get().map(|f| f as HFONT)
}

pub(super) fn label(id: usize) -> &'static str {
    match id {
        RESTORE => t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原", es: "Restaurar", de: "Wiederherstellen", fr: "Restaurer", tr: "Geri yükle", tw: "還原", uk: "Відновити"),
        DELETE => t!("Удалить", "Delete", ja: "削除", pt: "Excluir", zh: "删除", es: "Eliminar", de: "Löschen", fr: "Supprimer", tr: "Sil", tw: "刪除", uk: "Видалити"),
        // with a search it acts on what is shown, and says so
        RESTORE_ALL if !QUERY.with_borrow(|q| q.trim().is_empty()) => t!("Восстановить найденные", "Restore found", ja: "見つかった項目を元に戻す", pt: "Restaurar encontrados", zh: "还原找到的项目", es: "Restaurar los encontrados", de: "Gefundene wiederherstellen", fr: "Restaurer les éléments trouvés", tr: "Bulunanları geri yükle", tw: "還原找到的項目", uk: "Відновити знайдені"),
        RESTORE_ALL => t!("Восстановить все", "Restore all", ja: "すべて元に戻す", pt: "Restaurar tudo", zh: "全部还原", es: "Restaurar todo", de: "Alle wiederherstellen", fr: "Tout restaurer", tr: "Hepsini geri yükle", tw: "全部還原", uk: "Відновити всі"),
        _ => t!("Очистить корзину", "Empty Recycle Bin", ja: "ごみ箱を空にする", pt: "Esvaziar Lixeira", zh: "清空回收站", es: "Vaciar la Papelera de reciclaje", de: "Papierkorb leeren", fr: "Vider la Corbeille", tr: "Geri Dönüşüm Kutusu'nu boşalt", tw: "清理資源回收筒", uk: "Очистити Кошик"),
    }
}

pub(super) fn glyph(id: usize) -> &'static str {
    match id { RESTORE => "\u{E7A7}", DELETE => "\u{E74D}", RESTORE_ALL => "\u{E777}", _ => "\u{E894}" }
}

pub(crate) fn count() -> usize { ITEMS.with_borrow(|v| v.len()) }

pub(super) fn enabled(id: usize) -> bool {
    if LOADING.get() { return false; }
    match id { RESTORE | DELETE => put(LIST.get(), LVM_GETSELECTEDCOUNT, 0, 0) > 0, _ => count() > 0 }
}

pub(super) fn header_height() -> i32 {
    if EDIT.get().is_null() { 0 } else if crate::ui::look::COMPACT { 86 } else { 136 }
}

/// The header buttons, in a row under the title, as wide as their labels.
pub(super) unsafe fn buttons(h: HWND) -> Vec<(usize, RECT)> {
    if EDIT.get().is_null() { return vec![]; }
    let dc = GetDC(h);
    let of = SelectObject(dc, fonts()[1] as _);
    let (y0, y1) = if crate::ui::look::COMPACT { (crate::ui::sc(46), crate::ui::sc(74)) }
        else { (crate::ui::sc(84), crate::ui::sc(120)) };
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let mut x = crate::ui::sc(if crate::ui::look::COMPACT { 12 } else { 20 });
    let v: Vec<(usize, RECT)> = BTNS.iter().map(|&id| {
        let s: Vec<u16> = label(id).encode_utf16().collect();
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(dc, s.as_ptr(), s.len() as i32, &mut sz);
        let width = if crate::ui::look::COMPACT {
            (sz.cx + crate::ui::sc(24)).min(((cr.right - crate::ui::sc(64)) / 4).max(1))
        } else { crate::ui::sc(14) + crate::ui::sc(16) + crate::ui::sc(8) + sz.cx + crate::ui::sc(16) };
        let r = rc(x, y0, x + width, y1);
        x += width + crate::ui::sc(8);
        (id, r)
    }).collect();
    SelectObject(dc, of);
    ReleaseDC(h, dc);
    v
}

/// "Scanning the Recycle Bin…" while the folders are listed, then "Loading 12,400 / 27,259 (45%)".
pub(super) fn progress_text() -> String {
    let (done, total) = (READ.load(Relaxed), TOTAL.load(Relaxed));
    if PHASE.load(Relaxed) == 2 && total > 0 {
        let (n, pct) = (done.min(total), done.min(total) * 100 / total);
        tf!("Загрузка {} из {} ({}%)", "Loading {} of {} ({}%)", ja: "読み込み中 {} / {} ({}%)", pt: "Carregando {} de {} ({}%)", zh: "正在加载 {} / {}（{}%）", es: "Cargando {} de {} ({}%)", de: "Lade {} von {} ({}%)", fr: "Chargement de {} sur {} ({}%)", tr: "{} / {} yükleniyor (%{})", tw: "正在載入 {} / {}（{}%）", cs: "Načítání {} z {} ({}%)", ko: "{} / {} 불러오는 중 ({}%)", uk: "Завантаження {} із {} ({}%)", n, total, pct)
    } else {
        t!("Сканирование корзины…", "Scanning the Recycle Bin…", ja: "ごみ箱をスキャンしています…", pt: "Verificando a Lixeira…", zh: "正在扫描回收站…", es: "Analizando la Papelera de reciclaje…", de: "Papierkorb wird durchsucht…", fr: "Analyse de la Corbeille…", tr: "Geri Dönüşüm Kutusu taranıyor…", tw: "正在掃描資源回收筒…", cs: "Prohledávání koše…", ko: "휴지통을 살펴보는 중…", uk: "Сканування Кошика…").to_string()
    }
}

/// "5 275 items · 12.4 GB", or that the bin is empty.
pub(super) fn summary() -> String {
    if LOADING.get() { return progress_text(); }
    ALL.with_borrow(|v| {
        if v.is_empty() { return t!("Пусто", "Empty", ja: "空です", pt: "Vazia", zh: "空", es: "Vaciar", de: "Leer", fr: "Vider", tr: "Boşalt", tw: "空", uk: "Порожньо").to_string(); }
        let shown = ITEMS.with_borrow(|s| s.len());
        if shown != v.len() { return tf!("Найдено: {} из {}", "{} of {} items", ja: "{} / {} 個の項目", pt: "{} de {} itens", zh: "{} / {} 个项目", es: "{} de {} elementos", de: "{} von {} Elementen", fr: "{} sur {} éléments", tr: "{} / {} öğe", tw: "{} / {} 個項目", uk: "Знайдено: {} із {}", shown, v.len()); }
        let total: u64 = v.iter().map(|i| i.size).sum();
        tf!("Объектов: {} · {}", "{} items · {}", ja: "{} 個の項目 · {}", pt: "{} itens · {}", zh: "{} 个项目 · {}", es: "{} elementos · {}", de: "{} Elemente · {}", fr: "{} éléments · {}", tr: "{} öğe · {}", tw: "{} 個項目 · {}", uk: "Елементів: {} · {}", v.len(), size_text(total))
    })
}

pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, cr.right, cr.bottom));
    let old = SelectObject(dc, bmp as _);
    let pal = crate::ui::pal();
    let b = CreateSolidBrush(pal.bg);
    FillRect(dc, &cr, b);
    DeleteObject(b as _);
    crate::ui::backdrop(dc, cr);
    SetBkMode(dc, TRANSPARENT as i32);
    let [f_title, f_body, f_small, f_glyph] = fonts();
    let of = SelectObject(dc, f_body as _);
    let compact = crate::ui::look::COMPACT;
    let sr = if EDIT.get().is_null() { rc(0, 0, 0, 0) } else { super::standalone::search_rect(h) };
    if compact && !EDIT.get().is_null() {
        crate::ui::text(dc, &summary(), rc(crate::ui::sc(12), sr.top, sr.left - crate::ui::sc(6), sr.bottom), pal.text, DT_LEFT);
    } else if !compact {
        // the bin's own icon, full or empty, on a soft tile
        let tile = rc(crate::ui::sc(20), crate::ui::sc(24), crate::ui::sc(20) + crate::ui::sc(44), crate::ui::sc(68));
        crate::ui::fill(dc, tile, mix(pal.bg, pal.text, 0.07), crate::ui::sc(12));
        if BIG_ICON.get() == 0 {
            let mut si: SHSTOCKICONINFO = std::mem::zeroed();
            si.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
            let id = if count() > 0 { SIID_RECYCLERFULL } else { SIID_RECYCLER };
            if SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut si) >= 0 { BIG_ICON.set(si.hIcon as isize); }
        }
        let isz = crate::ui::sc(32);
        DrawIconEx(dc, tile.left + (crate::ui::sc(44) - isz) / 2, tile.top + (crate::ui::sc(44) - isz) / 2, BIG_ICON.get() as HICON, isz, isz, 0, ptr::null_mut(), DI_NORMAL);
        let tx = tile.right + crate::ui::sc(14);
        SelectObject(dc, f_title as _);
        crate::ui::text(dc, title(), rc(tx, crate::ui::sc(22), cr.right, crate::ui::sc(48)), pal.text, DT_LEFT);
        SelectObject(dc, f_small as _);
        crate::ui::text(dc, &summary(), rc(tx, crate::ui::sc(48), cr.right, crate::ui::sc(70)), pal.dim, DT_LEFT);
    }
    // a thin bar along the header while the bin is being scanned, so a full bin shows how far it is
    if LOADING.get() && !EDIT.get().is_null() {
        let bar = rc(crate::ui::sc(20), crate::ui::sc(header_height() - 5), cr.right - crate::ui::sc(20), crate::ui::sc(header_height() - 2));
        crate::ui::fill(dc, bar, mix(pal.bg, pal.text, 0.08), crate::ui::sc(2));
        let total = TOTAL.load(Relaxed);
        if total > 0 {
            let done = READ.load(Relaxed).min(total);
            let w = (bar.right - bar.left) as i64 * done as i64 / total as i64;
            if w > 0 { crate::ui::fill(dc, rc(bar.left, bar.top, bar.left + w as i32, bar.bottom), pal.accent, crate::ui::sc(2)); }
        }
    }
    if !EDIT.get().is_null() { super::standalone::paint_search(dc, sr, f_glyph); }
    // pill buttons: restore in the accent colour, the rest plain; greyed when they have nothing to act on
    for (id, r) in buttons(h) {
        let (en, hot) = (enabled(id), HOT.get() == id);
        let (bg, fg) = match id {
            _ if !en => (mix(pal.bg, pal.text, 0.04), crate::ui::off()),
            RESTORE => (if hot { mix(pal.accent, 0xFF_FFFF, 0.12) } else { pal.accent }, 0xFF_FFFF),
            _ => (mix(pal.bg, pal.text, if hot { 0.13 } else { 0.08 }), pal.text),
        };
        crate::ui::fill(dc, r, bg, if crate::ui::look::COMPACT { 0 } else { crate::ui::sc(10) });
        if crate::ui::look::COMPACT {
            SelectObject(dc, f_body as _);
            crate::ui::text(dc, label(id), r, if id == RESTORE && en { pal.bg } else { fg }, DT_CENTER);
            continue;
        }
        SelectObject(dc, f_glyph as _);
        crate::ui::text(dc, glyph(id), rc(r.left + crate::ui::sc(14), r.top, r.left + crate::ui::sc(30), r.bottom), fg, DT_LEFT);
        SelectObject(dc, f_body as _);
        crate::ui::text(dc, label(id), rc(r.left + crate::ui::sc(38), r.top, r.right - crate::ui::sc(12), r.bottom), fg, DT_LEFT);
    }
    SelectObject(dc, of);
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bmp as _);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

pub(super) unsafe fn draw(lp: LPARAM) -> LRESULT {
    let cd = &*(lp as *const NMLVCUSTOMDRAW);
    let list = cd.nmcd.hdr.hwndFrom;
    let dc = cd.nmcd.hdc;
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let pal = crate::ui::pal();
    let compact = look::COMPACT && EDIT.get().is_null();
    let (f_body, f_small) = if compact { ui::list_fonts() } else {
        let [_, body, small, _] = fonts();
        (body as isize, small as isize)
    };
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
        CDDS_POSTPAINT => {
            crate::ui::clear_below_rows(list, dc, cr, count() as isize);
            if count() == 0 && LOADING.get() {
                let mid = cr.bottom / 3;
                SetBkMode(dc, TRANSPARENT as i32);
                let of = SelectObject(dc, f_body as _);
                crate::ui::text(dc, &progress_text(), rc(0, mid - crate::ui::sc(10), cr.right, mid + crate::ui::sc(14)), pal.dim, DT_CENTER);
                SelectObject(dc, of);
            } else if count() == 0 {
                let big = crate::ui::font(44, 400, winrust_common::style::icon_face()) as HFONT;
                SetBkMode(dc, TRANSPARENT as i32);
                let mid = cr.bottom / 3;
                let of = SelectObject(dc, big as _);
                crate::ui::text(dc, "\u{E74D}", rc(0, mid - crate::ui::sc(44), cr.right, mid + crate::ui::sc(10)), mix(crate::ui::listbg(), pal.dim, 0.5), DT_CENTER);
                SelectObject(dc, f_body as _);
                let msg = if QUERY.with_borrow(|q| q.trim().is_empty()) { t!("Корзина пуста", "The Recycle Bin is empty", ja: "ごみ箱は空です", pt: "A Lixeira está vazia", zh: "回收站为空", es: "La Papelera de reciclaje está vacía", de: "Der Papierkorb ist leer", fr: "La Corbeille est vide", tr: "Geri Dönüşüm Kutusu boş", tw: "資源回收筒是空的", uk: "Кошик порожній") } else { t!("Ничего не найдено", "Nothing found", ja: "何も見つかりません", pt: "Nada encontrado", zh: "未找到任何内容", es: "No se encontró nada", de: "Nichts gefunden", fr: "Aucun résultat", tr: "Bir şey bulunamadı", tw: "找不到任何項目", ko: "검색 결과가 없습니다", uk: "Нічого не знайдено") };
                crate::ui::text(dc, msg, rc(0, mid + crate::ui::sc(16), cr.right, mid + crate::ui::sc(42)), pal.dim, DT_CENTER);
                SelectObject(dc, of);
                DeleteObject(big as _);
            }
            CDRF_DODEFAULT as isize
        }
        CDDS_ITEMPREPAINT => {
            let i = cd.nmcd.dwItemSpec;
            let row = ITEMS.with(|c| {
                let v = c.try_borrow().ok()?;
                let it = v.get(i)?;
                let fetch = (it.icon < 0 && !(compact && it.dir)).then(|| (it.orig.clone(), it.dir));
                let name = it.display_name().into_owned();
                Some((name, it.orig.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), it.deleted, it.size, it.dir, it.icon, fetch))
            });
            let Some((name, from, deleted, size, directory, mut icon, fetch)) = row else { return CDRF_DODEFAULT as isize };
            if let Some((orig, dir)) = fetch {
                icon = icon_of(&orig, dir);
                ITEMS.with(|c| if let Ok(mut v) = c.try_borrow_mut() {
                    if let Some(it) = v.get_mut(i).filter(|it| it.orig == orig && it.dir == dir && it.icon < 0) {
                        it.icon = icon;
                    }
                });
            }
            let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
            put(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
            let b = CreateSolidBrush(crate::ui::listbg());
            FillRect(dc, &rc(0, r.top, cr.right, r.bottom), b);
            DeleteObject(b as _);
            let cw = [0, 1, 2, 3].map(|k| put(list, LVM_GETCOLUMNWIDTH, k, 0) as i32);
            let x = [r.left, r.left + cw[0], r.left + cw[0] + cw[1], r.left + cw[0] + cw[1] + cw[2]];
            let himl = put(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
            let (mut iw, mut ih) = (0, 0);
            ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
            let left = x[0] + ui::sc(if compact { look::ICON_X } else { 16 });
            SetBkMode(dc, TRANSPARENT as i32);
            let of = SelectObject(dc, f_body as _);
            let label = if compact { ui::name_cell(r, x[1], iw) }
                else { rc(left + iw + ui::sc(12), r.top, x[1] - ui::sc(8), r.bottom) };
            let state = put(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_FOCUSED) as isize) as u32;
            let sel = state & LVIS_SELECTED != 0;
            let hot = crate::ui::row_hot() == i as isize;
            let focus = GetFocus() == list;
            if compact {
                let focused = focus && state & LVIS_FOCUSED != 0;
                if sel || hot || focused {
                    let mark = if ui::preferences::full_row_select() { ui::card_rect(r, cr) }
                        else { ui::label_bounds(dc, &name, r, label, x[1]) };
                    if sel || hot { ui::fill(dc, mark, if sel { pal.active } else { pal.hover }, 0); }
                    if focused { ui::frame_mark(dc, mark); }
                }
            } else {
                let pill = rc(ui::sc(6), r.top + ui::sc(2), cr.right - ui::sc(6), r.bottom - ui::sc(2));
                let bg = match (sel, focus) {
                    (true, true) => mix(ui::listbg(), pal.accent, if hot { 0.26 } else { 0.20 }),
                    (true, false) => mix(ui::listbg(), pal.text, 0.10),
                    _ if hot => mix(ui::listbg(), pal.text, 0.055),
                    _ => ui::listbg(),
                };
                if bg != ui::listbg() { ui::fill(dc, pill, bg, ui::sc(10)); }
                if sel { ui::fill(dc, rc(pill.left, pill.top + ui::sc(8), pill.left + ui::sc(3), pill.bottom - ui::sc(8)), if focus { pal.accent } else { pal.dim }, ui::sc(3)); }
            }
            let top = (r.top + r.bottom - ih) / 2;
            if compact && directory {
                ui::draw_folder_glyph(dc, left, top, iw, ih);
            } else if icon >= 0 {
                ui::draw_file_icon(himl, icon, dc, left, top, iw, ih);
            }
            ui::text(dc, &name, label, pal.text, DT_LEFT);
            SelectObject(dc, f_small as _);
            let dim = if sel && !compact { mix(pal.dim, pal.text, 0.45) } else { pal.dim };
            crate::ui::text(dc, &from, rc(x[1] + crate::ui::sc(10), r.top, x[2] - crate::ui::sc(8), r.bottom), dim, DT_LEFT | DT_PATH_ELLIPSIS);
            let date = if compact { crate::date_text(deleted) } else { ui::friendly_date(deleted) };
            crate::ui::text(dc, &date, rc(x[2] + crate::ui::sc(10), r.top, x[3] - crate::ui::sc(8), r.bottom), dim, DT_LEFT);
            crate::ui::text(dc, &size_text(size), rc(x[3], r.top, x[3] + cw[3] - crate::ui::sc(14), r.bottom), dim, DT_RIGHT);
            SelectObject(dc, of);
            CDRF_SKIPDEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

