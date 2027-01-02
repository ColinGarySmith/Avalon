//! Standalone drive mapping form. Use the Windows network provider only on Connect.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::ui::{self, sc, rc, fill, text, pal};
use windows_sys::Win32::{Storage::FileSystem::GetLogicalDrives, Graphics::Gdi::*, NetworkManagement::WNet::*, UI::{Input::KeyboardAndMouse::SetFocus}};
use std::ptr;

const LETTER: i32 = 10;
const SHARE: i32 = 11;
const REMEMBER: i32 = 12;
const WIDTH: i32 = 456;
const HEIGHT: i32 = 222;

fn title() -> &'static str { t!("Подключить сетевой диск", "Map network drive", tw: "連線網路磁碟機") }

fn mapping(letter: &str, share: &str) -> Option<(String, String)> {
    let drive = letter.trim().trim_end_matches(':').to_ascii_uppercase();
    let path = share.trim().trim_end_matches('\\');
    let (server, folder) = path.strip_prefix(r"\\")?.split_once('\\')?;
    if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_uppercase()
        || matches!(server, "" | "." | "?") || folder.is_empty() || folder.starts_with('\\')
        || path.contains('/') || path.contains('\0') { return None; }
    Some((format!("{drive}:"), path.to_owned()))
}

unsafe fn value(h: HWND, id: i32) -> String {
    let edit = GetDlgItem(h, id);
    let mut buf = vec![0u16; GetWindowTextLengthW(edit).max(0) as usize + 1];
    let len = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

unsafe fn connect(h: HWND) {
    let Some((local, remote)) = mapping(&value(h, LETTER), &value(h, SHARE)) else {
        crate::warn(h, t!("Укажите букву диска и сетевую папку.", "Enter a drive letter and a network folder, e.g. Z: and \\\\server\\share.", tw: "輸入磁碟機代號和網路資料夾，例如 Z: 和 \\\\server\\share。"));
        return;
    };
    let drive = w(&local);
    let share = w(&remote);
    let mut resource: NETRESOURCEW = std::mem::zeroed();
    resource.dwType = RESOURCETYPE_DISK;
    resource.lpLocalName = drive.as_ptr().cast_mut();
    resource.lpRemoteName = share.as_ptr().cast_mut();
    let remember = GetWindowLongPtrW(GetDlgItem(h, REMEMBER), GWLP_USERDATA) != 0;
    let flags = CONNECT_INTERACTIVE | if remember { CONNECT_UPDATE_PROFILE } else { CONNECT_TEMPORARY };
    let result = WNetAddConnection3W(h as _, &resource, ptr::null(), ptr::null(), flags);
    if result == 0 {
        DestroyWindow(h);
    } else if result != 1223 {
        crate::warn(h, &format!("{local}  {remote}\n\n{}", std::io::Error::from_raw_os_error(result as i32)));
    }
}

unsafe fn paint(h: HWND) {
    let mut ps = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let p = pal();
    fill(dc, rc(0, 0, sc(WIDTH), sc(HEIGHT)), p.line, 0);
    fill(dc, rc(1, 1, sc(WIDTH)-1, sc(HEIGHT)-1), p.bg, 0);
    fill(dc, rc(1, 1, sc(WIDTH)-1, sc(30)), ui::look::roles().title, 0);
    let old = SelectObject(dc, SendMessageW(GetDlgItem(h, SHARE), WM_GETFONT, 0, 0) as HFONT);
    SetBkMode(dc, TRANSPARENT as i32);
    text(dc, title(), rc(sc(12), 0, sc(390), sc(30)), p.text, DT_LEFT);
    text(dc, "×", rc(sc(415), 0, sc(WIDTH), sc(30)), p.text, DT_CENTER);
    for (top, label) in [(46,t!("Диск", "Drive", tw: "磁碟機")), (81,t!("Папка", "Folder", tw: "資料夾"))] {
        text(dc, label, rc(sc(16), sc(top), sc(104), sc(top+24)), p.text, DT_LEFT);
        fill(dc, rc(sc(109), sc(top), sc(if top == 46 { 157 } else { 440 }), sc(top+24)), ui::pill(), 0);
    }
    text(dc, r"\\server\share", rc(sc(170), sc(46), sc(440), sc(70)), p.dim, DT_LEFT);
    SelectObject(dc, old);
    EndPaint(h, &ps);
}

unsafe fn paint_button(item: &DRAWITEMSTRUCT) {
    let dc = item.hDC;
    let p = pal();
    let mut bounds = item.rcItem;
    let check = item.CtlID == REMEMBER as u32;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let focus = item.itemState & ODS_FOCUS != 0;
    let bg = if check { p.bg } else if pressed || focus { p.active } else { p.hover };
    fill(dc, bounds, bg, 0);
    let old = SelectObject(dc, SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT);
    SetBkMode(dc, TRANSPARENT as i32);
    if check {
        let top = (bounds.bottom - sc(14)) / 2;
        fill(dc, rc(0, top, sc(14), top + sc(14)), if focus { p.text } else { p.dim }, 0);
        fill(dc, rc(1, top + 1, sc(14)-1, top + sc(14)-1), p.bg, 0);
        if GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA) != 0 {
            fill(dc, rc(sc(3), top+sc(3), sc(11), top+sc(11)), p.text, 0);
        }
        bounds.left += sc(21);
    }
    text(dc, &value(GetParent(item.hwndItem), item.CtlID as i32), bounds, p.text, if check { DT_LEFT } else { DT_CENTER });
    SelectObject(dc, old);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return 1,
        WM_LBUTTONDOWN if ((lp >> 16) as i16 as i32) < sc(30) => {
            if lp as i16 as i32 >= sc(415) { DestroyWindow(h); }
            else { SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0); }
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            let bg = if m == WM_CTLCOLOREDIT { ui::pill() } else { pal().bg };
            SetTextColor(dc, pal().text);
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_DRAWITEM => { paint_button(&*(lp as *const DRAWITEMSTRUCT)); return 1; }
        WM_COMMAND => match wp as u16 as i32 {
            REMEMBER => {
                let button = GetDlgItem(h, REMEMBER);
                let checked = GetWindowLongPtrW(button, GWLP_USERDATA) == 0;
                SetWindowLongPtrW(button, GWLP_USERDATA, checked as isize);
                InvalidateRect(button, ptr::null(), 0);
            }
            IDOK => connect(h),
            IDCANCEL => { DestroyWindow(h); }
            _ => {}
        },
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

pub(crate) fn map_drive_dialog(owner: HWND) {
    unsafe {
        ui::init_scale();
        ui::dark_mode();
        let instance = GetModuleHandleW(ptr::null());
        let class = w("RustExplorerMapDrive");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed() });
        let pos = winrust_common::place::centered(sc(WIDTH), sc(HEIGHT));
        let h = CreateWindowExW(WS_EX_CONTROLPARENT, class.as_ptr(), w(title()).as_ptr(), WS_POPUP | WS_CLIPCHILDREN,
            pos.x, pos.y, pos.w, pos.h, GetAncestor(owner, GA_ROOT), ptr::null_mut(), instance, ptr::null());
        if h.is_null() { return; }
        let font = ui::font(12, 400, ui::ui_face()) as HFONT;
        let drives = GetLogicalDrives();
        let free = (3..26).rev().find(|i| drives & (1 << i) == 0).map_or(String::new(), |i| format!("{}:", (b'A'+i) as char));
        for (id, label, style, x, y, width, height) in [
            (LETTER, free.as_str(), ES_AUTOHSCROLL as u32, 115, 50, 38, 18),
            (SHARE, "", ES_AUTOHSCROLL as u32, 115, 85, 319, 18),
            (REMEMBER, t!("Подключать при входе", "Reconnect at sign-in", tw: "登入時重新連線"), BS_OWNERDRAW as u32, 109, 117, 323, 24),
            (IDOK, t!("Подключить", "Connect", tw: "連線"), BS_OWNERDRAW as u32, 235, 175, 98, 28),
            (IDCANCEL, t!("Отмена", "Cancel", tw: "取消"), BS_OWNERDRAW as u32, 342, 175, 98, 28),
        ] {
            let class_name = if id == LETTER || id == SHARE { "EDIT" } else { "BUTTON" };
            let control = CreateWindowExW(0, w(class_name).as_ptr(), w(label).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                sc(x), sc(y), sc(width), sc(height), h, id as _, instance, ptr::null());
            SendMessageW(control, WM_SETFONT, font as usize, 0);
            if id == LETTER { SendMessageW(control, 0xC5, 2, 0); }
        }
        ShowWindow(h, SW_SHOW);
        SetFocus(GetDlgItem(h, SHARE));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && matches!(msg.wParam, 13 | 27) && GetAncestor(msg.hwnd, GA_ROOT) == h {
                SendMessageW(h, WM_COMMAND, if msg.wParam == 13 { IDOK } else { IDCANCEL } as usize, 0);
            } else if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font);
    }
}

#[cfg(test)]
mod tests {
    use super::mapping;
    #[test]
    fn accepts_only_letter_and_share() {
        assert_eq!(mapping("q:", r"\\nas\data\"), Some(("Q:".into(), r"\\nas\data".into())));
        for path in [r"\local", r"\\server", r"\\?\C:\", r"\\.\pipe", r"\\server\\share"] {
            assert!(mapping("Z", path).is_none());
        }
        assert!(mapping("1", r"\\nas\data").is_none());
    }
}
