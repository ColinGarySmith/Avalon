#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::SetFocus, Shell::{DefSubclassProc, SetWindowSubclass}}};
use std::ptr::{null, null_mut};

pub(crate) const PANEL_ID: i32 = 0x6173;
pub(super) const SHARE: u32 = u32::MAX;
pub(super) struct Command {
    pub id: u32,
    pub glyph: &'static str,
    pub label: String,
    pub divider: bool,
}

struct Panel {
    owner: HWND,
    list: HWND,
    dir: PathBuf,
    file: PathBuf,
    rows: Vec<Command>,
    entries: Vec<share::ShareEntry>,
    pitch: i32,
    hot: i32,
    top: i32,
    down: i32,
}

fn placement(width: i32, column: i32, panel: i32) -> i32 {
    column.min(width / 2).min(width - panel).max(0)
}

pub(crate) unsafe fn click(h: HWND, list: HWND, index: usize) {
    let Some((dir, file, folder)) = ST.with_borrow(|s| {
        s.rows.get(index).filter(|r| !r.hdr).map(|r| (s.dir.clone(), s.dir.join(&r.name), r.dir))
    }) else { return };
    if folder { activate(h, file, true); return; }
    let paths = std::slice::from_ref(&file);
    if jobs::busy() || sh::is_portable(&file) || zipx::split_zip(&dir).is_some() {
        item_menu(h, &dir, paths, None);
        return;
    }
    let (mut rows, entries) = commands(paths, &extras(&dir, paths));
    // Keep the same commands in the same order, without spending a whole row on a separator.
    let mut divider = false;
    rows.retain_mut(|cmd| {
        if cmd.id == 0 { divider = true; return false; }
        cmd.divider = std::mem::take(&mut divider);
        true
    });
    let mut bounds: RECT = std::mem::zeroed();
    GetClientRect(list, &mut bounds);
    let mut row: RECT = std::mem::zeroed();
    let details = SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize;
    let pitch = if details && SendMessageW(list, LVM_GETITEMRECT, index, &mut row as *mut _ as isize) != 0 {
        (row.bottom - row.top).max(ui::sc(16))
    } else { ui::sc(ui::DETAILS_ROW_H) };
    let col = if details { SendMessageW(list, LVM_GETCOLUMNWIDTH, 0, 0) as i32 } else { bounds.right };
    let head = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    let mut header: RECT = std::mem::zeroed();
    if details && IsWindowVisible(head) != 0 { GetWindowRect(head, &mut header); }
    let y = header.bottom - header.top;
    let width = ui::sc(223).min(bounds.right * 2 / 3);
    let x = placement(bounds.right, col, width);
    let height = (bounds.bottom - y).min((rows.len() as i32 + 1) * pitch);
    if height < 2 * pitch || width < ui::sc(90) { item_menu(h, &dir, paths, None); return; }
    let panel = CreateWindowExW(0, windows_sys::core::w!("STATIC"), windows_sys::core::w!("File actions"),
        WS_CHILD | WS_CLIPSIBLINGS, x, y, width, height, list, PANEL_ID as HMENU, null_mut(), null());
    if panel.is_null() { return; }
    let state = Box::into_raw(Box::new(Panel { owner: h, list, dir, file, rows, entries, pitch, hot: -1, top: 0, down: -1 }));
    if SetWindowSubclass(panel, Some(proc), 1, state as usize) == 0 {
        drop(Box::from_raw(state));
        DestroyWindow(panel);
        return;
    }
    ShowWindow(panel, SW_SHOWNA);
    SetFocus(panel);
}

impl Panel {
    fn count(&self) -> i32 { self.rows.len() as i32 }
    fn visible(&self, r: RECT) -> i32 { (r.bottom / self.pitch - 1).max(1) }
    fn hit(&self, y: i32) -> i32 {
        if y < self.pitch { return -1; }
        let i = self.top + y / self.pitch - 1;
        if i < self.count() { i } else { -1 }
    }

    unsafe fn paint(&self, h: HWND, r: RECT) {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        let p = ui::pal();
        ui::fill(dc, r, p.line, 0);
        ui::fill(dc, RECT { left: 1, top: 1, right: r.right-1, bottom: r.bottom-1 }, p.bg, 0);
        let font = ui::font(12, 400, ui::ui_face());
        let icons = ui::font(13, 400, "Segoe MDL2 Assets");
        let old = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as i32);
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
        let more = self.top + self.visible(r) < self.count();
        if more || self.top > 0 {
            let arrow = match (self.top > 0, more) { (true,true) => "↕", (true,false) => "↑", _ => "↓" };
            ui::text(dc, arrow, RECT { left: r.right-ui::sc(18), top: 0, right: r.right, bottom: self.pitch }, p.dim, flags);
        }
        ui::text(dc, &name, RECT { left: ui::sc(9), top: 0, right: r.right-ui::sc(22), bottom: self.pitch }, p.accent, flags);
        for (n, cmd) in self.rows.iter().enumerate().skip(self.top as usize) {
            let y = (n as i32 - self.top + 1) * self.pitch;
            if y >= r.bottom { break; }
            let cell = RECT { left: 1, top: y, right: r.right-1, bottom: y+self.pitch };
            if n as i32 == self.hot { ui::fill(dc, cell, p.hover, 0); }
            if cmd.divider {
                ui::fill(dc, RECT { left: ui::sc(6), top: y, right: r.right-ui::sc(6), bottom: y+1 }, p.line, 0);
            }
            SelectObject(dc, icons as _);
            ui::text(dc, cmd.glyph, RECT { left: ui::sc(8), ..cell }, p.dim, flags);
            SelectObject(dc, font as _);
            ui::text(dc, &cmd.label, RECT { left: ui::sc(30), right: cell.right-ui::sc(6), ..cell }, p.text, flags);
        }
        SelectObject(dc, old);
        DeleteObject(font as _);
        DeleteObject(icons as _);
        EndPaint(h, &ps);
    }
}

unsafe fn run(h: HWND, state: *mut Panel) {
    let s = &mut *state;
    let Some(cmd) = s.rows.get(s.hot as usize) else { return };
    let (owner, list, dir, file, id) = (s.owner, s.list, s.dir.clone(), s.file.clone(), cmd.id);
    let entries = std::mem::take(&mut s.entries);
    let mut at = POINT { x: 0, y: (s.hot - s.top + 1) * s.pitch };
    ClientToScreen(h, &mut at);
    SetFocus(list);
    if !ST.with_borrow(|st| st.dir == dir && st.list == list) { return; }
    invoke(owner, &dir, &[file], id, entries, at);
}

pub(super) unsafe fn invoke(owner: HWND, dir: &Path, paths: &[PathBuf], id: u32, entries: Vec<share::ShareEntry>, at: POINT) {
    if jobs::busy() && matches!(id, MENU_DELETE | MENU_ERASE | MENU_RENAME | MENU_EXTRACT | MENU_ZIP | MENU_MORE) { return; }
    if id == SHARE {
        let m = CreatePopupMenu();
        for e in &entries { menu::item(m, e.id as usize, e.glyph, &e.label, false); }
        let chosen = menu::track_at(owner, m, Some(at)) as u32;
        if share::is_share_id(chosen) { share::execute(owner, chosen, &entries, paths); }
    } else if id == MENU_MORE {
        dispatch(owner, dir, paths, sh::show(owner, paths, &extras(dir, paths), Some(at), true));
    } else {
        dispatch(owner, dir, paths, Ok(sh::MenuChoice::Custom(id)));
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize, _: usize, data: usize) -> isize {
    let state = data as *mut Panel;
    if msg == WM_NCDESTROY {
        windows_sys::Win32::UI::Shell::RemoveWindowSubclass(h, Some(proc), 1);
        drop(Box::from_raw(state));
        return DefSubclassProc(h, msg, wp, lp);
    }
    let s = &mut *state;
    let mut r = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let y = (lp >> 16) as i16 as i32;
    match msg {
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_KILLFOCUS => { DestroyWindow(h); return 0; }
        WM_GETDLGCODE => return DLGC_WANTALLKEYS as isize,
        WM_ERASEBKGND => return 1,
        WM_PAINT => { s.paint(h, r); return 0; }
        WM_MOUSEMOVE => {
            let i = s.hit(y);
            if s.hot == i { return 0; }
            s.hot = i;
        }
        WM_MOUSEWHEEL => {
            s.top = (s.top - (wp >> 16) as i16 as i32 / 120 * 3).clamp(0, (s.count()-s.visible(r)).max(0));
            s.hot = -1;
        }
        WM_LBUTTONDOWN => {
            if y < s.pitch {
                if (lp as i16 as i32) < r.right - ui::sc(22) { SetFocus(s.list); return 0; }
                s.top = if s.top == 0 { (s.count()-s.visible(r)).max(0) } else { 0 };
                s.hot = -1;
            }
            s.down = s.hit(y);
        }
        WM_LBUTTONUP => {
            s.hot = s.hit(y);
            if s.hot >= 0 && s.hot == s.down { run(h, state); }
            return 0;
        }
        WM_KEYDOWN => match wp {
            27 | 37 => { SetFocus(s.list); return 0; }
            13 | 32 => { run(h, state); return 0; }
            38 | 40 | 35 | 36 => {
                s.hot = match wp {
                    36 => 0,
                    35 => s.count()-1,
                    38 if s.hot <= 0 => s.count()-1,
                    38 => s.hot-1,
                    _ => (s.hot+1) % s.count(),
                };
                s.top = s.top.min(s.hot).max(s.hot-s.visible(r)+1);
            }
            _ => return 0,
        },
        _ => return DefSubclassProc(h, msg, wp, lp),
    }
    InvalidateRect(h, null(), 0);
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn column_stays_inside_the_active_pane() {
        assert_eq!(placement(1400, 1050, 220), 700);
        assert_eq!(placement(900, 360, 220), 360);
        assert_eq!(placement(400, 350, 220), 180);
    }
}
